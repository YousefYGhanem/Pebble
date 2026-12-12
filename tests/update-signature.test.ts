import crypto from 'node:crypto'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { spawnSync } from 'node:child_process'
import { expect, test } from 'vitest'
import { UPDATE_KEY, releaseMessage, verifyRelease } from '../app/main/update-signature'

const SCRIPT = path.join(__dirname, '../build/update-sign.cjs')
const signer = require(SCRIPT) as { releaseMessage: (v: string, b: Buffer) => Buffer }

test('the app checks updates with the committed public key', () => {
  const file = fs.readFileSync(path.join(__dirname, '../build/update-key.pub'), 'utf8')
  expect(file.split('\n').filter(l => l && !l.startsWith('#'))).toEqual([UPDATE_KEY])
})

test('the release script and the app sign the same message', () => {
  const data = Buffer.from('installer bytes')
  expect(signer.releaseMessage('1.2.3', data)).toEqual(releaseMessage('1.2.3', data))
})

test('signed by the script, checked by the app: only this file, as this version', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'pebble-sign-'))
  const { privateKey, publicKey } = crypto.generateKeyPairSync('ed25519')
  const seed = Buffer.from(privateKey.export({ format: 'jwk' }).d!, 'base64url').toString('hex')
  const pub = Buffer.from(publicKey.export({ format: 'jwk' }).x!, 'base64url').toString('hex')
  const exe = path.join(dir, 'Pebble-Setup-1.2.3.exe')
  fs.writeFileSync(exe, 'MZ the installer')
  const r = spawnSync(process.execPath, [SCRIPT, 'sign', exe, '1.2.3'], { env: { ...process.env, PEBBLE_UPDATE_SIGNING_KEY: seed }, encoding: 'utf8' })
  expect(r.status, r.stderr).toBe(0)
  const sig = fs.readFileSync(`${exe}.sig2`, 'utf8')
  const data = fs.readFileSync(exe)
  expect(verifyRelease(data, '1.2.3', sig, pub)).toBe(true)
  expect(verifyRelease(data, '1.2.4', sig, pub)).toBe(false) // an old signed installer offered as a newer release
  expect(verifyRelease(Buffer.from('MZ tampered'), '1.2.3', sig, pub)).toBe(false)
  expect(verifyRelease(data, '1.2.3', sig, UPDATE_KEY)).toBe(false) // another key
  expect(verifyRelease(data, '1.2.3', 'abcd', pub)).toBe(false)
  // no key: the release step fails instead of shipping an unsigned update
  expect(spawnSync(process.execPath, [SCRIPT, 'sign', exe, '1.2.3'], { env: { ...process.env, PEBBLE_UPDATE_SIGNING_KEY: '' } }).status).toBe(1)
  fs.rmSync(dir, { recursive: true, force: true })
})
