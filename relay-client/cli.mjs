#!/usr/bin/env node
import { randomBytes, createHash } from 'node:crypto'
import { readFileSync, writeFileSync, mkdirSync, lstatSync, realpathSync, renameSync, unlinkSync, rmdirSync } from 'node:fs'
import { homedir, hostname } from 'node:os'
import { join, isAbsolute } from 'node:path'
import { spawn, spawnSync } from 'node:child_process'
import { connect as dial } from 'node:net'
import { setTimeout as sleep } from 'node:timers/promises'
import { createInterface } from 'node:readline/promises'
import { connect } from './channel.mjs'
import { keyPair, sharedKey, sameCode, compareCode, loginLink } from './login.mjs'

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
  // Blood falls back to HOME for station files. Only an explicit relay home
  // should isolate admission and benchmark locks from local workers.
  const env = { ...process.env }
  if (!env.THREADLANE_RELAY_HOME) delete env.THREADLANE_RELAY_HOME
  const child = spawn(localProgram(), ['--relay-stdio', node], { stdio: ['pipe','pipe','inherit'], env })
  child.on('error', () => child.stdout.destroy())
  return { source: child.stdout, sink: child.stdin, onExit: fn => child.once('exit', fn), close: () => child.kill() }
}
// Ask until a person approved this device in the browser. Every other answer means that it did not happen yet.
async function approved(url, path, auth, link) {
  console.log(`Open this page and approve this device:\n\n${link}\n`)
  if (process.platform === 'darwin' && !process.env.THREADLANE_NO_BROWSER) spawn('/usr/bin/open', [link], { stdio: 'ignore' }).on('error', () => {})
  const until = Date.now() + 10 * 60000
  while (Date.now() < until) {
    try {
      const res = await fetch(`${url}${path}`, { headers: { Authorization: `Bearer ${auth}` }, redirect: 'error', signal: AbortSignal.timeout(10000) })
      if (res.ok) return await res.json()
      await res.body?.cancel()
    } catch { /* offline for a moment */ }
    await sleep(2000)
  }
  throw Error('Nobody approved this device within ten minutes. Start again.')
}
function exists(file) { try { lstatSync(join(dir, file)); return true } catch { return false } }
async function devices(c) {
  const res = await fetch(`${c.url}/v1/spaces/${c.space}/peers`, { headers: { Authorization: `Bearer ${c.token}` }, redirect: 'error', signal: AbortSignal.timeout(10000) })
  if (!res.ok) { await res.body?.cancel(); throw Error(`Relay request rejected (${res.status})`) }
  const list = (await res.json()).devices
  if (!Array.isArray(list)) throw Error('Invalid relay answer')
  return list.filter(d => isId(d.id) && typeof d.pub === 'string').map(d => ({ id: d.id, name: name(d.name), pub: d.pub }))
}
function accepted(d) { return exists(`hub-${d.name}.json`) && machineConfig(d.name).peer === d.id }
// A phone gets the board and a worker gets tickets, so neither may be used as the other.
function onlyWorker(c) { if (c.phone) throw Error('This device is a phone, not a worker'); return c }
async function accept(node, extra = {}) {
  const c = signedInConfig()
  const waiting = (await devices(c)).filter(d => d.name === name(node) && !accepted(d))
  if (waiting.length !== 1) throw Error(waiting.length ? 'Several devices wait under that name. Revoke it and join again' : 'No device waits under that name')
  const d = waiting[0]
  save(`hub-${node}.json`, { url: c.url, space: c.space, token: c.token, peer: d.id, key: sharedKey(c.keys.priv, d.pub, c.space, d.id), ...extra })
}
// The way in for a phone while it is switched on in Threadlane: a port that blood/phones.blood picks, and its code.
// shortcut: only the main space, not those under spaces/. Take the space's name once a phone should show another one.
function phoneDoor() {
  let door
  try { door = JSON.parse(readFileSync(join(process.env.THREADLANE_BLOOD_HOME || join(home, '.threadlane-blood'), 'phone.json'), 'utf8')) } catch { return }
  if (door.on !== true || typeof door.code !== 'string' || !/^[A-HJ-NP-Z2-9]{16}$/.test(door.code)) return
  return { port: 47264 + 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789'.indexOf(door.code[0]) % 16, code: door.code }
}
function openPhoneDoor() {
  const door = phoneDoor()
  if (!door) throw Error('The phone is switched off')
  const socket = dial(door.port, '127.0.0.1')
  socket.write(`${door.code}\n`)
  return { source: socket, sink: socket }
}
// Stay reachable until the relay refuses this device or the person stops it.
async function serve(c, role, streams, ready = () => true) {
  process.once('SIGTERM', () => process.exit(0))
  process.once('SIGINT', () => process.exit(0))
  let delay = 1000
  for (;;) {
    if (!ready()) { await sleep(2000); continue }
    try { await connect(c, role, () => { delay = 1000; return streams() }) }
    catch (e) {
      // A phone is away most of the time, so waiting for it in vain is no reason to wait longer the next time.
      if (role === 'hub' && e.message === 'Peer pairing timed out') { delay = 1000 } else console.error(e.message)
      if (/\(401\)|\(403\)|\(404\)/.test(e.message)) return 2
    }
    await sleep(delay + randomBytes(2).readUInt16BE() % 1000)
    delay = Math.min(30000, delay * 2)
  }
}
function signedInConfig() {
  const c = readConfig('owner.json', false)
  if (!c.keys) throw Error('This computer has a space without a sign-in. Use invite instead')
  return c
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
  } else if (verb === 'login') {
    if (exists('owner.json')) throw Error('This computer already has a relay space')
    const c = { url: endpoint(node), space: id(), token: token(), keys: keyPair() }
    const own = name(folder || hostname().split('.')[0].replace(/[^A-Za-z0-9_-]/g, '-').slice(0, 64))
    await approved(c.url, `/v1/spaces/${c.space}/peers`, c.token, loginLink(c.url, { role: 'hub', id: c.space, name: own, pub: c.keys.pub, hash: hash(c.token) }))
    save('owner.json', c)
    console.log(`Signed in. On another computer, run: threadlane-relay join ${c.url} NAME`)
  } else if (verb === 'join') {
    const url = endpoint(node), worker = name(folder), keys = keyPair(), peer = id(), secret = token()
    if (exists(`peer-${worker}.json`)) throw Error('This computer already joined under that name')
    station(worker)
    const hub = await approved(url, `/v1/logins/${peer}`, secret, loginLink(url, { role: 'peer', id: peer, name: worker, pub: keys.pub, hash: hash(secret) }))
    if (!isId(hub.space) || typeof hub.pub !== 'string') throw Error('Invalid relay answer')
    // The relay passed on both public keys. Only equal codes on both computers show that it did not change them.
    const code = compareCode(hub.space, peer, hub.pub, keys.pub)
    const input = createInterface({ input: process.stdin, output: process.stdout })
    const typed = await input.question(`On ${name(hub.name)}, run "threadlane-relay devices" and type the code that it shows for ${worker}: `)
    input.close()
    if (!sameCode(typed, code)) throw Error('The codes differ, so nothing was set up. Do not accept this device. Revoke it there and start again')
    save(`peer-${worker}.json`, { url, space: hub.space, peer, key: sharedKey(keys.priv, hub.pub, hub.space, peer), token: secret })
    station(worker, true)
    console.log(`The codes match. On ${hub.name}, run "threadlane-relay accept ${worker}". Then start "threadlane-relay worker ${worker}" here.`)
  } else if (verb === 'devices') {
    const c = signedInConfig()
    const list = await devices(c)
    if (!list.length) console.log('No device has joined yet.')
    for (const d of list) console.log(accepted(d) ? `${d.name}  Accepted` : `${d.name}  Waiting  ${compareCode(c.space, d.id, c.keys.pub, d.pub)}`)
  } else if (verb === 'accept') {
    await accept(node)
    console.log(`Accepted ${node}. Next, run: threadlane machines relay ${node}`)
  } else if (verb === 'invite') {
    const { url, space, token: owner } = readConfig('owner.json', false)
    const c = { url, space, token: owner, peer: id(), key: token() }
    const invite = token()
    await provision(`hub-${name(node)}.json`, c, () => api(c, 'POST', `/peers/${c.peer}`, { inviteHash: hash(invite) }))
    console.log('tl1.' + Buffer.from(JSON.stringify({ url: c.url, space: c.space, peer: c.peer, key: c.key, invite, node })).toString('base64url'))
  } else if (verb === 'claim') {
    const raw = readFileSync(0, 'utf8').trim()
    if (!raw.startsWith('tl1.') || raw.length > 4096) throw Error('Invalid invitation')
    let v; try { v = JSON.parse(Buffer.from(raw.slice(4), 'base64url')) } catch { throw Error('Invalid invitation') }
    if (v.phone) throw Error('This code is for an iPhone, not for a worker')
    const c = { url: endpoint(v.url), space: v.space, peer: v.peer, key: v.key, token: token() }
    if (!isId(c.space) || !isId(c.peer) || !isToken(c.key) || !isToken(v.invite)) throw Error('Invalid invitation')
    const worker = name(v.node)
    station(worker)
    await provision(`peer-${worker}.json`, c, () => api(c, 'POST', `/peers/${c.peer}/claim`, { deviceHash: hash(c.token) }, v.invite))
    station(worker, true)
    console.log(`Paired ${v.node}.`)
  } else if (verb === 'revoke') {
    if (exists(`hub-${name(node)}.json`)) {
      const c = machineConfig(node)
      await api(c, 'DELETE', `/peers/${c.peer}`)
      unlinkSync(join(dir, `hub-${node}.json`))
    } else {
      // Devices that joined but were never accepted.
      const c = signedInConfig()
      const waiting = (await devices(c)).filter(d => d.name === node)
      if (!waiting.length) throw Error('There is no device with that name')
      for (const d of waiting) await api(c, 'DELETE', `/peers/${d.id}`)
    }
    console.log('Device revoked. Existing remote jobs are not canceled by revocation.')
  } else if (verb === 'check') {
    onlyWorker(machineConfig(node))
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
    await connect(onlyWorker(machineConfig(node)), 'hub', () => ({ source: process.stdin, sink: process.stdout }))
  } else if (verb === 'phone') {
    if (!exists(`hub-${name(node)}.json`)) await accept(node, { phone: true })
    const c = machineConfig(node)
    if (!c.phone) throw Error('This device was accepted as a worker, not as a phone')
    console.log(`${node} can connect while this runs and Settings lets a phone connect.`)
    return serve(c, 'hub', openPhoneDoor, phoneDoor)
  } else if (verb === 'worker') {
    const c = workerConfig(node)
    station(node, true)
    return serve(c, 'peer', () => startWorker(node))
  } else throw Error('Usage: threadlane-relay login URL [NAME] | join URL NAME | devices | accept NAME | phone NAME | init URL | invite NAME | claim | map NAME PATH | revoke NAME | worker NAME')
  return 0
}
try { process.exitCode = await main() } catch (e) { console.error(e.message); process.exitCode = 2 }
