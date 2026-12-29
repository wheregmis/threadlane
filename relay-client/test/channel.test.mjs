import test from 'node:test'
import assert from 'node:assert/strict'
import { randomBytes } from 'node:crypto'
import { Channel, CHUNK } from '../channel.mjs'

const key = randomBytes(32).toString('hex')
const ctx = 'space/device'
function pair(a = key, b = key, context = ctx) {
  const hub = new Channel('hub', a, ctx), peer = new Channel('peer', b, context)
  hub.acceptHello(peer.hello()); peer.acceptHello(hub.hello())
  return [hub, peer]
}
test('mutual proof, independent directions, full-size encrypted data', () => {
  const [h, p] = pair()
  assert.equal(p.open(h.seal(Buffer.alloc(0))).length, 0)
  assert.equal(h.open(p.seal(Buffer.alloc(0))).length, 0)
  const payload = randomBytes(CHUNK)
  assert.deepEqual(p.open(h.seal(payload)), payload)
  assert.deepEqual(h.open(p.seal(payload)), payload)
  assert.throws(() => h.seal(Buffer.alloc(CHUNK + 1)))
})
test('wrong secret, wrong space, tampering, replay, and wrong direction fail closed', () => {
  const [a, b] = pair(key, randomBytes(32).toString('hex'))
  assert.throws(() => b.open(a.seal(Buffer.alloc(0))))
  const [c, d] = pair(key, key, 'another/device')
  assert.throws(() => d.open(c.seal(Buffer.alloc(0))))
  const [h, p] = pair()
  const frame = h.seal(Buffer.from('private project data'))
  const corrupt = Buffer.from(frame); corrupt[0] ^= 1
  assert.throws(() => p.open(corrupt))
  assert.throws(() => h.open(frame))
  assert.equal(p.open(frame).toString(), 'private project data')
  assert.throws(() => p.open(frame))
  const [, other] = pair()
  assert.throws(() => other.open(frame))
})
test('new session derives fresh keys; replayed challenge cannot authenticate', () => {
  const [h1, p1] = pair(), [h2, p2] = pair()
  const data = Buffer.from('same text')
  assert.notDeepEqual(h1.seal(data), h2.seal(data))
  const impostor = new Channel('hub', key, ctx)
  impostor.acceptHello(p1.hello())
  assert.throws(() => p2.open(impostor.seal(Buffer.alloc(0))))
})

test('malformed ephemeral key or same-role handshake is refused', () => {
  const h = new Channel('hub', key, ctx), p = new Channel('peer', key, ctx)
  assert.throws(() => h.acceptHello(h.hello()))
  const bad = Buffer.from(p.hello()); bad.fill(0, 33)
  assert.throws(() => h.acceptHello(bad))
  assert.throws(() => h.acceptHello(p.hello().subarray(0, 33)))
})
