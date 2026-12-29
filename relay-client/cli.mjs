#!/usr/bin/env node
import { randomBytes, createHash } from 'node:crypto'
import { readFileSync, writeFileSync, mkdirSync, lstatSync, realpathSync, renameSync, unlinkSync, rmdirSync } from 'node:fs'
import { homedir } from 'node:os'
import { join, isAbsolute } from 'node:path'
import { spawn, spawnSync } from 'node:child_process'
import { setTimeout as sleep } from 'node:timers/promises'
import { connect } from './channel.mjs'

const home = process.env.THREADLANE_RELAY_HOME || homedir()
const dir = process.env.THREADLANE_CLOUD_DIR || join(home, '.threadlane-cloud')
const token = () => randomBytes(32).toString('hex')
const id = () => randomBytes(16).toString('hex')
const hash = s => createHash('sha256').update(s).digest('hex')
const isId = s => typeof s === 'string' && /^[a-f0-9]{32}$/.test(s)
const isToken = s => typeof s === 'string' && /^[a-f0-9]{64}$/.test(s)
const name = s => { if (typeof s !== 'string' || !/^[A-Za-z0-9_][A-Za-z0-9_-]{0,63}$/.test(s) || s === 'Local') throw Error('Invalid machine name'); return s }
const label = s => { if (typeof s !== 'string' || !/^[A-Za-z0-9_][A-Za-z0-9_-]{0,159}$/.test(s)) throw Error('Invalid project label'); return s }
function endpoint(s) {
  const u = new URL(s)
  if (u.username || u.password || u.search || u.hash || u.pathname !== '/' || (u.protocol !== 'https:' && !(u.protocol === 'http:' && ['127.0.0.1','localhost','[::1]'].includes(u.hostname)))) throw Error('Use a HTTPS relay origin (HTTP loopback for local testing only)')
  return u.origin
}
function privateFile(path, directory = false) {
  const st = lstatSync(path)
  if (!(directory ? st.isDirectory() : st.isFile()) || st.uid !== process.getuid() || (st.mode & 0o077) !== 0) throw Error('Relay settings must be private and owned by you')
}
function setup() { if (!isAbsolute(dir)) throw Error('Relay config directory must be absolute'); mkdirSync(dir, { recursive: true, mode: 0o700 }); privateFile(dir, true) }
function load(file) { const path = join(dir, file); privateFile(path); return JSON.parse(readFileSync(path, 'utf8')) }
function save(file, value) { writeFileSync(join(dir, file), JSON.stringify(value) + '\n', { mode: 0o600, flag: 'wx' }) }
function readConfig(file, needsPeer = true) {
  const c = load(file)
  c.url = endpoint(c.url)
  if (!isId(c.space) || !isToken(c.token) || needsPeer && (!isId(c.peer) || !isToken(c.key))) throw Error('Invalid relay config')
  return c
}
async function api(c, method, suffix, body, auth = c.token) {
  const res = await fetch(`${c.url}/v1/spaces/${c.space}${suffix}`, { method, headers: { Authorization: `Bearer ${auth}`, ...(body ? { 'Content-Type': 'application/json' } : {}) }, body: body ? JSON.stringify(body) : undefined, redirect: 'error', signal: AbortSignal.timeout(10000) })
  if (!res.ok) { await res.body?.cancel(); const error = Error(`Relay request rejected (${res.status})`); error.status = res.status; throw error }
  await res.body?.cancel()
}
// Keep credentials on an uncertain network failure: the request may have succeeded.
// A definite client rejection never wedges a later valid enrollment under the same name.
async function provision(file, value, action) {
  save(file, value)
  try { await action() } catch (error) {
    if (error.status >= 400 && error.status < 500) unlinkSync(join(dir, file))
    throw error
  }
}
function station(node, create = false) {
  const path = join(home, '.threadlane-worker.json')
  try { privateFile(path); const old = JSON.parse(readFileSync(path, 'utf8')); if (old.node !== node || old.workspace !== '' || !Array.isArray(old.projects)) throw Error('Existing station is not this managed worker; not overwritten') }
  catch (error) {
    if (error.code !== 'ENOENT') throw error
    if (create) {
      try { writeFileSync(path, JSON.stringify({ node, workspace: '', projects: [] }) + '\n', { mode: 0o600, flag: 'wx' }) }
      catch (e) { if (e.code !== 'EEXIST') throw e; station(node) }
    }
  }
}
function machineConfig(node) { return readConfig(`hub-${name(node)}.json`) }
function workerConfig(node) { return readConfig(`peer-${name(node)}.json`) }
function localProgram() { const p = process.env.THREADLANE_WORKER_PROGRAM || join(home, '.local/bin/threadlane-blood'); if (!isAbsolute(p)) throw Error('Threadlane program must have an absolute path'); return p }
function startWorker(node) {
  const child = spawn(localProgram(), ['--relay-stdio', node], { stdio: ['pipe','pipe','inherit'], env: { ...process.env, THREADLANE_RELAY_HOME: home } })
  child.on('error', () => child.stdout.destroy())
  return { source: child.stdout, sink: child.stdin, onExit: fn => child.once('exit', fn), close: () => child.kill() }
}
async function main() {
  const [verb, node, folder] = process.argv.slice(2)
  setup()
  if (verb === 'init') {
    const c = { url: endpoint(node), space: id(), token: token() }
    const bootstrap = process.env.RELAY_BOOTSTRAP_TOKEN || readFileSync(0, 'utf8').trim()
    if (!isToken(bootstrap)) throw Error('Provide the 64-character hex relay bootstrap token via stdin')
    await provision('owner.json', c, () => api(c, 'POST', '', { ownerHash: hash(c.token) }, bootstrap))
    console.log('Relay space created.')
  } else if (verb === 'invite') {
    const c = { ...readConfig('owner.json', false), peer: id(), key: token() }
    const invite = token()
    await provision(`hub-${name(node)}.json`, c, () => api(c, 'POST', `/peers/${c.peer}`, { inviteHash: hash(invite) }))
    console.log('tl1.' + Buffer.from(JSON.stringify({ url: c.url, space: c.space, peer: c.peer, key: c.key, invite, node })).toString('base64url'))
  } else if (verb === 'claim') {
    const raw = readFileSync(0, 'utf8').trim()
    if (!raw.startsWith('tl1.') || raw.length > 4096) throw Error('Invalid invitation')
    let v; try { v = JSON.parse(Buffer.from(raw.slice(4), 'base64url')) } catch { throw Error('Invalid invitation') }
    const c = { url: endpoint(v.url), space: v.space, peer: v.peer, key: v.key, token: token() }
    if (!isId(c.space) || !isId(c.peer) || !isToken(c.key) || !isToken(v.invite)) throw Error('Invalid invitation')
    const worker = name(v.node)
    station(worker)
    await provision(`peer-${worker}.json`, c, () => api(c, 'POST', `/peers/${c.peer}/claim`, { deviceHash: hash(c.token) }, v.invite))
    station(worker, true)
    console.log(`Paired ${v.node}.`)
  } else if (verb === 'revoke') {
    const c = machineConfig(node)
    await api(c, 'DELETE', `/peers/${c.peer}`)
    unlinkSync(join(dir, `hub-${node}.json`))
    console.log('Device revoked. Existing remote jobs are not canceled by revocation.')
  } else if (verb === 'check') {
    machineConfig(node)
    console.log('Relay pairing is configured.')
  } else if (verb === 'map') {
    workerConfig(node)
    const path = join(home, '.threadlane-worker.json')
    if (typeof folder !== 'string' || !isAbsolute(folder)) throw Error('Select an absolute project directory')
    const at = realpathSync(folder)
    if (!isAbsolute(folder) || at === '/' || at === realpathSync(home) || !lstatSync(at).isDirectory()) throw Error('Select an explicit project directory')
    let proof; try { proof = JSON.parse(readFileSync(0, 'utf8')) } catch { throw Error('Provide the mapping proof from the hub via stdin') }
    const place = label(proof.label)
    if (typeof proof.git !== 'boolean' || !['origin','alternate','roots','prefix'].every(k => proof[k] === undefined || typeof proof[k] === 'string')) throw Error('Invalid mapping proof')
    const git = (...args) => { const r = spawnSync('git', ['-C', at, ...args], { encoding: 'utf8', timeout: 10000, maxBuffer: 65536 }); return r.status === 0 ? r.stdout.trim() : null }
    const actual = git('rev-parse', '--is-inside-work-tree') === 'true'
    if (actual !== proof.git) throw Error('Checkout type does not match the hub project')
    if (proof.git) {
      const canonical = s => s?.replace(/^(https?:\/\/)[^/@]+@/, '$1').replace(/\.git$/, '')
      const origin = canonical(git('remote', 'get-url', 'origin'))
      const roots = s => s?.split(/\s+/).sort().join(' ')
      if (proof.origin ? !origin || ![canonical(proof.origin), canonical(proof.alternate)].includes(origin) : !proof.roots || roots(git('rev-list', '--max-parents=0', 'HEAD')) !== roots(proof.roots)) throw Error('Checkout is not the matching repository')
      if (git('rev-parse', '--show-prefix') !== (proof.prefix || '')) throw Error('Checkout subdirectory does not match the hub project')
    }
    const lock = join(home, ".threadlane-worker-setup.lock")
    mkdirSync(lock, { mode: 0o700 })
    let tmp
    try {
      let cfg = { node: name(node), workspace: '', projects: [] }
      try { privateFile(path); cfg = JSON.parse(readFileSync(path, 'utf8')) } catch (e) { if (e.code !== 'ENOENT') throw e }
      if (cfg.node !== node || cfg.workspace !== '' || !Array.isArray(cfg.projects)) throw Error('Existing worker identity or legacy workspace differs; not overwritten')
      if (cfg.projects.some(p => p.name === label(place) && p.dir !== at)) throw Error('Project label already points elsewhere; not overwritten')
      if (!cfg.projects.some(p => p.name === place)) cfg.projects.push({ name: label(place), dir: at })
      tmp = `${path}.${id()}`
      writeFileSync(tmp, JSON.stringify(cfg) + '\n', { mode: 0o600, flag: 'wx' })
      renameSync(tmp, path)
      tmp = undefined
      console.log('Mapped locally. Only this named checkout will be accepted.')
    } finally {
      try { if (tmp) unlinkSync(tmp) } catch (error) { if (error.code !== 'ENOENT') throw error } finally { rmdirSync(lock) }
    }
  } else if (verb === 'hub') {
    await connect(machineConfig(node), 'hub', () => ({ source: process.stdin, sink: process.stdout }))
  } else if (verb === 'worker') {
    const c = workerConfig(node)
    station(node, true)
    let stopping = false
    process.once('SIGTERM', () => { stopping = true; process.exit(0) })
    process.once('SIGINT', () => { stopping = true; process.exit(0) })
    let delay = 1000
    while (!stopping) {
      try { await connect(c, 'peer', () => { delay = 1000; return startWorker(node) }) }
      catch (e) { console.error(e.message); if (/\(401\)|\(403\)|\(404\)/.test(e.message)) return 2 }
      await sleep(delay + randomBytes(2).readUInt16BE() % 1000)
      delay = Math.min(30000, delay * 2)
    }
  } else throw Error('Usage: threadlane-relay init URL | invite NAME | claim | map NAME PATH | revoke NAME | worker NAME')
  return 0
}
try { process.exitCode = await main() } catch (e) { console.error(e.message); process.exitCode = 2 }
