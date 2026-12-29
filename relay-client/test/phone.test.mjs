// The iPhone app's Swift side against this client. A small server stands in for the relay, so that it can also misbehave.
import test from 'node:test'
import assert from 'node:assert/strict'
import { spawn, execFileSync } from 'node:child_process'
import { createHash, randomBytes } from 'node:crypto'
import { mkdtempSync, rmSync } from 'node:fs'
import { createServer } from 'node:http'
import { connect as dial } from 'node:net'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { PassThrough } from 'node:stream'
import { fileURLToPath } from 'node:url'
import { WebSocketServer } from 'ws'
import { connect } from '../channel.mjs'
import { compareCode, keyPair, sharedKey } from '../login.mjs'

const here = name => fileURLToPath(new URL(name, import.meta.url))
const id = () => randomBytes(16).toString('hex'), secret = () => randomBytes(32).toString('hex')

test('the iPhone app speaks to this client', { skip: process.platform !== 'darwin' && 'needs Swift', timeout: 60_000 }, async t => {
  const root = mkdtempSync(join(tmpdir(), 'threadlane-phone-test-')), program = join(root, 'phone'), children = new Set()
  execFileSync('xcrun', ['swiftc', '-swift-version', '5', '-parse-as-library', here('../../ios/Relay.swift'), here('phone.swift'), '-o', program], { stdio: 'inherit' })
  const run = (...args) => {
    const child = spawn(program, args, { stdio: ['pipe', 'pipe', 'inherit'] })
    children.add(child)
    let out = ''
    child.stdout.on('data', data => { out += data })
    child.line = async n => { while (out.split('\n').length <= n + 1) await new Promise(done => child.stdout.once('data', done)); return out.split('\n')[n] }
    return child
  }

  // The relay: it answers a sign-in with `hub`, and joins the two ends of a pair. `spoil` may change a frame to the phone.
  let hub, asked, spoil = data => data
  const pairs = new Map(), logins = []
  const server = createServer((req, res) => {
    logins.push(req.headers.authorization)
    if (req.url !== `/v1/logins/${asked?.id}` || logins.length < 2) return res.writeHead(401).end()
    res.end(JSON.stringify(hub))
  })
  new WebSocketServer({ server }).on('connection', (ws, req) => {
    const [path, role] = req.url.split('?role=')
    const other = pairs.get(path)
    ws.role = role
    if (!other) { pairs.set(path, ws); ws.on('close', () => { if (!ws.other) pairs.delete(path) }); return }
    pairs.delete(path)
    for (const [from, to] of [[ws, other], [other, ws]]) {
      from.other = to
      let frames = 0
      from.on('message', data => to.send(to.role === 'peer' ? spoil(data, frames++) : data))
      from.on('close', () => to.close())
      from.send('{"type":"ready"}')
    }
  })
  await new Promise(done => server.listen(0, '127.0.0.1', done))
  const url = `http://127.0.0.1:${server.address().port}`
  t.after(() => { for (const c of children) c.kill(); server.closeAllConnections(); server.close(); rmSync(root, { recursive: true, force: true }) })

  await t.test('both show the same code', async () => {
    const values = [id(), id(), keyPair().pub, keyPair().pub]
    assert.equal(await run('code', ...values).line(0), compareCode(...values).replaceAll('-', ''))
  })

  await t.test('a phone joins after a person compared the code, and not with another one', async () => {
    for (const right of [true, false]) {
      const keys = keyPair(), child = run('join', url)
      const link = new URL(await child.line(0))
      asked = JSON.parse(Buffer.from(link.searchParams.get('r'), 'base64url'))
      hub = { space: id(), name: 'Mac', pub: keys.pub }
      logins.length = 0
      assert.equal(link.origin + link.pathname, `${url}/login`)
      assert.deepEqual(Object.keys(asked).sort(), ['hash', 'id', 'name', 'pub', 'role'])
      assert.equal(asked.role, 'peer')
      const code = compareCode(hub.space, asked.id, keys.pub, asked.pub)
      child.stdin.end(right ? `${code.toLowerCase()} \n` : `${compareCode(hub.space, asked.id, keyPair().pub, asked.pub)}\n`)
      const said = await child.line(1)
      if (!right) { assert.match(said, /codes differ/); continue }
      const { token, ...rest } = JSON.parse(said)
      assert.deepEqual(rest, { url, space: hub.space, peer: asked.id, key: sharedKey(keys.priv, asked.pub, hub.space, asked.id) })
      assert.equal(createHash('sha256').update(token).digest('hex'), asked.hash)
      assert.equal(logins.at(-1), `Bearer ${token}`)
    }
    assert.match(await run('join', 'http://relay.example').line(0), /Type the address/)
  })

  // What the phone's side of the app hears after `said`, and how the Mac's side ended.
  async function talk({ wrongKey = false, wrongCode = false, said = 'hello' } = {}) {
    const pairing = { url, space: id(), peer: id(), key: secret(), token: secret() }
    const child = run('door', JSON.stringify(pairing))
    const [port, code] = (await child.line(0)).split(' ')
    const pipe = new PassThrough()
    let opened = false
    const mac = connect({ ...pairing, key: wrongKey ? secret() : pairing.key }, 'hub', () => { opened = true; return { source: pipe, sink: pipe } }).then(() => '', e => e.message)
    const socket = dial(Number(port), '127.0.0.1')
    let heard = Buffer.alloc(0)
    const closed = new Promise(done => socket.on('close', done).on('error', () => {}))
    const enough = new Promise(done => socket.on('data', data => { heard = Buffer.concat([heard, data]); if (heard.length >= said.length) done() }))
    socket.write(`${wrongCode ? secret().slice(32) : code}\n`)
    socket.write(said)
    await Promise.race([closed, enough])
    const answer = { heard: heard.toString(), opened }
    socket.destroy()
    child.kill()
    if (!wrongCode) answer.mac = await mac
    return answer
  }
  await t.test('bytes arrive whole and in order', async () => {
    const said = randomBytes(300_000).toString('hex')
    const { heard, mac } = await talk({ said })
    assert.ok(heard === said)
    assert.equal(mac, '')
  })
  await t.test('another key opens nothing on either side', async () => {
    const { heard, opened, mac } = await talk({ wrongKey: true })
    assert.deepEqual([heard, opened], ['', false])
    assert.match(mac, /^$|failed/)
  })
  await t.test('a frame that was changed or repeated is not passed on', async () => {
    let first
    for (const bad of [data => { data[0] ^= 1; return data }, () => first]) {
      // Frame 0 is the hello, 1 the proof, and 2 the first that carries data.
      spoil = (data, n) => { if (n === 1) first = Buffer.from(data); return n === 2 ? bad(data) : data }
      const { heard, opened } = await talk()
      assert.deepEqual([heard, opened], ['', true])
    }
    spoil = data => data
  })
  await t.test('another app on the phone gets nowhere without the code', async () => {
    const { heard, opened } = await talk({ wrongCode: true })
    assert.deepEqual([heard, opened], ['', false])
    assert.equal([...pairs.values()].filter(ws => ws.role === 'peer').length, 0)
    for (const ws of pairs.values()) ws.terminate()
  })
})
