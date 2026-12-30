// Signs Pebble installers, so installed copies can check an update came from you before they install it.
//
//   node build/update-sign.cjs keygen <private-key-file>   writes the secret key there (keep it, outside the repo) and
//                                                          build/update-key.pub (committed)
//   node build/update-sign.cjs sign <installer> <version>  with the hex secret key in $PEBBLE_UPDATE_SIGNING_KEY: writes
//                                                          <installer>.sig2
//   node build/update-sign.cjs verify <installer> <version>
//
// A .sig2 is the ed25519 signature of releaseMessage(): the version and the installer's SHA-256, so an older signed
// installer can't pass for a newer release. Same format as Pebble Native's (pebble-update), its own key. The secret
// key is never printed.
const crypto = require('node:crypto')
const fs = require('node:fs')
const path = require('node:path')

const PRODUCT = 'pebble'
const PUBLIC_FILE = path.join(__dirname, 'update-key.pub')
const PKCS8 = Buffer.from('302e020100300506032b657004220420', 'hex') // ed25519 private key, before the 32-byte seed
const SPKI = Buffer.from('302a300506032b6570032100', 'hex') // ed25519 public key, before the 32 bytes

const releaseMessage = (version, installer) =>
  Buffer.from(`pebble-update\n${PRODUCT}\n${version}\n${crypto.createHash('sha256').update(installer).digest('hex')}`)
const keyHex = text => text.split('\n').filter(l => !l.trim().startsWith('#')).join('').replace(/\s/g, '')
const publicKey = hex => crypto.createPublicKey({ key: Buffer.concat([SPKI, Buffer.from(keyHex(hex), 'hex')]), format: 'der', type: 'spki' })
const verify = (installer, version, sigHex, pubHex) => {
  const sig = Buffer.from(sigHex.trim(), 'hex')
  return sig.length === 64 && crypto.verify(null, releaseMessage(version, installer), publicKey(pubHex), sig)
}

function main([cmd, a, b]) {
  if (cmd === 'keygen' && a) {
    if (fs.existsSync(a)) throw new Error(`${a} exists: not overwriting a key`)
    const { privateKey, publicKey: pub } = crypto.generateKeyPairSync('ed25519')
    const seed = Buffer.from(privateKey.export({ format: 'jwk' }).d, 'base64url')
    fs.writeFileSync(a, seed.toString('hex'), { mode: 0o600 })
    fs.writeFileSync(PUBLIC_FILE, `# Pebble's update key (build/update-sign.cjs). The secret half is the PEBBLE_UPDATE_SIGNING_KEY secret.\n${Buffer.from(pub.export({ format: 'jwk' }).x, 'base64url').toString('hex')}\n`)
    console.log(`wrote the secret key to ${a} (keep it safe) and the public key to ${PUBLIC_FILE}`)
  } else if (cmd === 'sign' && a && b) {
    const seed = Buffer.from(keyHex(process.env.PEBBLE_UPDATE_SIGNING_KEY ?? ''), 'hex')
    if (seed.length !== 32) throw new Error('PEBBLE_UPDATE_SIGNING_KEY is not set, or not 64 hex characters')
    const key = crypto.createPrivateKey({ key: Buffer.concat([PKCS8, seed]), format: 'der', type: 'pkcs8' })
    fs.writeFileSync(`${a}.sig2`, crypto.sign(null, releaseMessage(b, fs.readFileSync(a)), key).toString('hex'))
    console.log(`signed ${a} as ${b}`)
  } else if (cmd === 'verify' && a && b) {
    if (!verify(fs.readFileSync(a), b, fs.readFileSync(`${a}.sig2`, 'utf8'), fs.readFileSync(PUBLIC_FILE, 'utf8'))) throw new Error(`${a}.sig2 does not match ${a} as ${b}`)
    console.log(`the signature is valid for ${b}`)
  } else throw new Error('usage: keygen <private-key-file> | sign <installer> <version> | verify <installer> <version>')
}

if (require.main === module) {
  try { main(process.argv.slice(2)) } catch (e) { console.error(`update-sign: ${e.message}`); process.exit(1) }
}
module.exports = { releaseMessage, verify, PKCS8 }
