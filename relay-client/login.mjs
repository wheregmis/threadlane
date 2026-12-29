import { createPrivateKey, createPublicKey, diffieHellman, generateKeyPairSync, hkdfSync, pbkdf2Sync } from 'node:crypto'

// Without letters and digits that are mistaken for each other.
const LETTERS = 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789'
const LABEL = 'threadlane-relay-login-v1'

export function keyPair() {
  const { privateKey, publicKey } = generateKeyPairSync('x25519')
  return {
    priv: privateKey.export({ type: 'pkcs8', format: 'der' }).toString('base64url'),
    pub: publicKey.export({ type: 'spki', format: 'der' }).toString('base64url')
  }
}

// What an invitation carries otherwise: the secret that the two endpoints share and the relay never sees.
export function sharedKey(priv, pub, space, peer) {
  const privateKey = createPrivateKey({ key: Buffer.from(priv, 'base64url'), type: 'pkcs8', format: 'der' })
  const publicKey = createPublicKey({ key: Buffer.from(pub, 'base64url'), type: 'spki', format: 'der' })
  if (publicKey.asymmetricKeyType !== 'x25519') throw Error('Invalid public key')
  const shared = diffieHellman({ privateKey, publicKey })
  return Buffer.from(hkdfSync('sha256', shared, '', `${LABEL}/${space}/${peer}`, 32)).toString('hex')
}

// A relay that swapped keys would need two sets of keys with the same code while a person waits for the page. PBKDF2
// makes each try slow, so 80 bits are enough, and short enough to type. Apple's systems have it too, for the iPhone app.
export function compareCode(space, peer, hubPub, peerPub) {
  const bytes = pbkdf2Sync(`${space}/${peer}/${hubPub}/${peerPub}`, LABEL, 600000, 10, 'sha256')
  let bits = BigInt('0x' + bytes.toString('hex')), code = ''
  for (let i = 0; i < 16; i++) { code = LETTERS[Number(bits & 31n)] + code; bits >>= 5n }
  return code.match(/.{4}/g).join('-')
}

export function sameCode(typed, code) {
  const plain = s => s.toUpperCase().replace(/[\s-]/g, '')
  return plain(typed) === plain(code)
}

// Everything in the link is public. The relay keeps nothing before a signed-in person approves it.
export function loginLink(url, ask) {
  return `${url}/login?r=${Buffer.from(JSON.stringify(ask)).toString('base64url')}`
}
