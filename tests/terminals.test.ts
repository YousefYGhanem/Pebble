import { execFileSync } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { test, expect } from 'vitest'
import { install, mendPath, refresh, snippet } from '../app/main/agents/terminals'

const hasBash = (() => { try { execFileSync('bash', ['--version']); return true } catch { return false } })()

/** The DEBUG trap an interactive bash ends up with after reading this .bashrc. */
function trapAfter(rc: string): string {
  const file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'pebble-bash-')), 'rc')
  fs.writeFileSync(file, rc)
  return execFileSync('bash', ['--rcfile', file, '-i', '-c', 'trap -p DEBUG'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim()
}

test.skipIf(!hasBash)('the bash snippet runs after a DEBUG trap you already have, and is added only once', () => {
  const pebble = snippet('bash', { nativeExe: 'C:/x/pebble-native.exe', minSeconds: 10 })
  expect(trapAfter(`trap 'echo "it'\\''s" >/dev/null' DEBUG\n${pebble}`)).toBe(`trap -- '__pebble_start; echo "it'\\''s" >/dev/null' DEBUG`)
  expect(trapAfter(`${pebble}\n${pebble}`)).toBe("trap -- '__pebble_start' DEBUG")
  // bash-preexec owns the trap: Pebble joins its list instead
  expect(execFileSync('bash', ['-c', `bash_preexec_imported=defined; preexec_functions=(x)\n${pebble}\n${pebble}\necho "\${preexec_functions[*]}"`], { encoding: 'utf8' }).trim()).toBe('x __pebble_start')
}, 30000)

test('a block written for an old helper path is brought up to date; one already right, or none, is left alone', () => {
  const file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'pebble-ps-')), 'profile.ps1')
  fs.writeFileSync(file, 'Set-Alias ll ls\r\n')
  const old = { nativeExe: 'C:\\Old\\pebble-native.exe', minSeconds: 10 }, now = { nativeExe: 'C:\\New\\pebble-native.exe', minSeconds: 10 }
  expect(refresh('powershell', now, '', file)).toBe(false) // never added: stays out
  install('powershell', old, '', file)
  expect(refresh('powershell', now, '', file)).toBe(true)
  const text = fs.readFileSync(file, 'utf8')
  expect(text).toContain('C:\\New\\pebble-native.exe')
  expect(text).not.toContain('C:\\Old')
  expect(text.startsWith('Set-Alias ll ls')).toBe(true)
  expect(refresh('powershell', now, '', file)).toBe(false) // already right: not written again
})

test('only an unpaired quote mark is taken out of PATH', () => {
  expect(mendPath('C:\\a;C:\\b";C:\\c')).toBe('C:\\a;C:\\b;C:\\c')
  expect(mendPath('C:\\a;"C:\\b;x";C:\\c')).toBe('C:\\a;"C:\\b;x";C:\\c')
})
