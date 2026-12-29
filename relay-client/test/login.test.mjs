import test from 'node:test'
import assert from 'node:assert/strict'
import { keyPair, sharedKey, compareCode, sameCode, loginLink } from '../login.mjs'

const space = 'a'.repeat(32), peer = 'b'.repeat(32)
test('both devices derive one secret, and another device or space does not', () => {
  const hub = keyPair(), worker = keyPair(), other = keyPair()
  const key = sharedKey(hub.priv, worker.pub, space, peer)
  assert.match(key, /^[a-f0-9]{64}$/)
  assert.equal(sharedKey(worker.priv, hub.pub, space, peer), key)
  assert.notEqual(sharedKey(other.priv, hub.pub, space, peer), key)
  assert.notEqual(sharedKey(worker.priv, hub.pub, peer, space), key)
  assert.throws(() => sharedKey(worker.priv, 'AAAA', space, peer))
})
test('a swapped key on either side changes the code', () => {
  const hub = keyPair(), worker = keyPair(), relay = keyPair()
  const code = compareCode(space, peer, hub.pub, worker.pub)
  assert.match(code, /^([A-HJ-NP-Z2-9]{4}-){3}[A-HJ-NP-Z2-9]{4}$/)
  assert.equal(compareCode(space, peer, hub.pub, worker.pub), code)
  assert.notEqual(compareCode(space, peer, relay.pub, worker.pub), code)
  assert.notEqual(compareCode(space, peer, hub.pub, relay.pub), code)
  assert.ok(sameCode(` ${code.toLowerCase().replaceAll('-', ' ')} `, code))
  assert.ok(!sameCode('', code) && !sameCode(code.slice(1), code))
})
test('the link holds only public values', () => {
  const { pub, priv } = keyPair()
  const ask = { role: 'peer', id: peer, name: 'box', pub, hash: 'c'.repeat(64) }
  const link = new URL(loginLink('https://relay.example', ask))
  assert.equal(link.pathname, '/login')
  assert.deepEqual(JSON.parse(Buffer.from(link.searchParams.get('r'), 'base64url')), ask)
  assert.ok(!link.href.includes(priv) && pub.length === 59 && link.searchParams.get('r').length < 1024)
})
