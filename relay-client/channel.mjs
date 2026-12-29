import { randomBytes, hkdfSync, createCipheriv, createDecipheriv, generateKeyPairSync, createPublicKey, diffieHellman } from 'node:crypto'
import WebSocket from 'ws'

export const FRAME = 65536
export const CHUNK = FRAME - 16

// TLS authenticates the relay. A distinct QR/invitation secret authenticates the
// endpoints, never the relay. Both fresh challenges scope independent GCM keys.
export class Channel {
  constructor(role, key, context) {
    this.role = role
    this.key = Buffer.from(key, 'hex')
    this.context = context
    this.challenge = randomBytes(32)
    const ephemeral = generateKeyPairSync('x25519')
    this.privateKey = ephemeral.privateKey
    this.publicKey = ephemeral.publicKey.export({ type: 'spki', format: 'der' })
    this.sent = 0n
    this.received = 0n
  }
  hello() { return Buffer.concat([Buffer.of(this.role === 'hub' ? 1 : 2), this.challenge, this.publicKey]) }
  acceptHello(data) {
    if (this.tx || data.length !== 77 || data[0] !== (this.role === 'hub' ? 2 : 1)) throw Error('Invalid peer challenge')
    const peer = createPublicKey({ key: data.subarray(33), type: 'spki', format: 'der' })
    if (peer.asymmetricKeyType !== 'x25519') throw Error('Invalid ephemeral key')
    const salt = this.role === 'hub' ? Buffer.concat([this.hello(), data]) : Buffer.concat([data, this.hello()])
    const shared = diffieHellman({ privateKey: this.privateKey, publicKey: peer })
    const ikm = Buffer.concat([shared, this.key])
    const derive = dir => Buffer.from(hkdfSync('sha256', ikm, salt, `threadlane-relay-v1/${this.context}/${dir}`, 32))
    this.tx = derive(this.role)
    this.rx = derive(this.role === 'hub' ? 'peer' : 'hub')
    this.privateKey = undefined
    this.key.fill(0)
    shared.fill(0)
    ikm.fill(0)
  }
  nonce(counter) {
    const nonce = Buffer.alloc(12)
    nonce.writeBigUInt64BE(counter, 4)
    return nonce
  }
  seal(data) {
    if (!this.tx || data.length > CHUNK) throw Error('Invalid relay frame')
    const cipher = createCipheriv('aes-256-gcm', this.tx, this.nonce(this.sent++))
    return Buffer.concat([cipher.update(data), cipher.final(), cipher.getAuthTag()])
  }
  open(data) {
    if (!this.rx || data.length < 16 || data.length > FRAME) throw Error('Invalid encrypted frame')
    const cipher = createDecipheriv('aes-256-gcm', this.rx, this.nonce(this.received))
    cipher.setAuthTag(data.subarray(-16))
    const plain = Buffer.concat([cipher.update(data.subarray(0, -16)), cipher.final()])
    this.received++
    return plain
  }
}

// One session, with no buffering across reconnection. Threadlane's existing
// ticket/ack protocol, not the relay, owns retry and durable execution state.
export function connect(config, role, streams) {
  const url = new URL(`/v1/spaces/${config.space}/peers/${config.peer}/ws`, config.url)
  url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:'
  url.searchParams.set('role', role)
  const channel = new Channel(role, config.key, `${config.space}/${config.peer}`)
  const ws = new WebSocket(url, { headers: { Authorization: `Bearer ${config.token}` }, maxPayload: FRAME, handshakeTimeout: 10000, perMessageDeflate: false, followRedirects: false })
  return new Promise((resolve, reject) => {
    let state = 'waiting', closed = false, io, pending, lastPong = Date.now()
    const stop = (error) => {
      if (closed) return
      closed = true
      clearInterval(heartbeat)
      clearTimeout(deadline)
      io?.source.destroy()
      if (io?.sink !== process.stdout) io?.sink.destroy()
      io?.close?.()
      ws.terminate()
      error ? reject(error) : resolve()
    }
    const deadline = setTimeout(() => stop(Error('Peer pairing timed out')), 55000)
    const heartbeat = setInterval(() => {
      if (ws.readyState !== WebSocket.OPEN) return
      if (Date.now() - lastPong > 45000) return stop(Error('Relay heartbeat timed out'))
      ws.ping()
    }, 15000)
    ws.on('pong', () => { lastPong = Date.now() })
    ws.on('unexpected-response', (_req, res) => { res.resume(); stop(Error(`Relay connection rejected (${res.statusCode})`)) })
    ws.on('error', () => stop(Error('Relay connection failed')))
    ws.on('close', () => stop())
    const send = data => new Promise((done, fail) => ws.send(data, { binary: true }, err => err ? fail(err) : done()))
    async function pump() {
      try {
        for await (const data of io.source) {
          if (closed) break
          for (let i = 0; i < data.length; i += CHUNK) await send(channel.seal(data.subarray(i, i + CHUNK)))
        }
        stop()
      } catch { stop(Error('Relay stream interrupted')) }
    }
    ws.on('message', (data, binary) => {
      try {
        if (state === 'waiting') {
          if (binary || data.toString() !== '{"type":"ready"}') throw Error('Invalid relay readiness')
          state = 'hello'
          ws.send(channel.hello(), { binary: true })
        } else if (state === 'hello') {
          if (!binary) throw Error('Expected binary challenge')
          channel.acceptHello(data)
          state = 'confirm'
          ws.send(channel.seal(Buffer.alloc(0)), { binary: true })
        } else if (state === 'confirm') {
          if (!binary || channel.open(data).length !== 0) throw Error('Peer authentication failed')
          state = 'stream'
          clearTimeout(deadline)
          io = streams()
          io.source.on('error', () => stop())
          io.sink.on('error', () => stop())
          io.onExit?.(() => stop())
          void pump()
        } else {
          if (!binary) throw Error('Expected encrypted data')
          const plain = channel.open(data)
          if (!plain.length) throw Error('Empty relay data')
          // Bound buffered writes; pause upstream until the underlying pipe drains.
          if (io.sink.writableLength > 1024 * 1024) throw Error('Relay receiver backpressure limit')
          if (!io.sink.write(plain) && !pending) {
            pending = true
            ws.pause()
            io.sink.once('drain', () => { pending = false; if (!closed) ws.resume() })
          }
        }
      } catch { stop(Error('Relay peer authentication or framing failed')) }
    })
  })
}
