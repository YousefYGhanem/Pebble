import crypto from 'node:crypto'

/** The public half of Pebble's update key (build/update-key.pub; a test keeps the two the same). */
export const UPDATE_KEY = 'a822d38ca156eeb6b6dd99ad334520d6379f5c04ff74e159615e619fe785c834'
const SPKI = Buffer.from('302a300506032b6570032100', 'hex') // ed25519 public key, before the 32 bytes

/** What a .sig2 signs: the version and the installer's SHA-256 (build/update-sign.cjs writes it the same way). */
export const releaseMessage = (version: string, installer: Buffer) =>
  Buffer.from(`pebble-update\npebble\n${version}\n${crypto.createHash('sha256').update(installer).digest('hex')}`)

/** True when sigHex is the update key's signature of this installer as this version. */
export function verifyRelease(installer: Buffer, version: string, sigHex: string, keyHex = UPDATE_KEY): boolean {
  const sig = Buffer.from(sigHex.trim(), 'hex')
  if (sig.length !== 64) return false
  const key = crypto.createPublicKey({ key: Buffer.concat([SPKI, Buffer.from(keyHex, 'hex')]), format: 'der', type: 'spki' })
  return crypto.verify(null, releaseMessage(version, installer), key, sig)
}
