import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { test, expect } from 'vitest'
import { Chat } from '../app/main/ai/chat'
import { cliError, freeError, geminiEvent, openaiEvent, transcript, type Ask } from '../app/main/ai/providers'
import type { ProviderId } from '../app/shared/chat'

const vault = { encrypt: (s: string) => 'enc:' + Buffer.from(s).toString('base64'), decrypt: (s: string) => Buffer.from(s.slice(4), 'base64').toString() }

function setup(provider: ProviderId, ask: (a: Ask) => Promise<void>) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'pebble-chat-'))
  return { dir, chat: new Chat(dir, vault, () => ({ provider, model: '' }), ask) }
}

test('an answer streams in; the key is stored encrypted and handed only to its provider', async () => {
  let got: Ask | undefined
  const { dir, chat } = setup('deepseek', async a => { got = a; a.onText('Hel'); a.onText('lo') })
  expect(chat.state().ready).toBe(false) // no key yet
  chat.setKey('deepseek', ' sk-123 ')
  expect(fs.readFileSync(path.join(dir, 'keys.secrets'), 'utf8')).not.toContain('sk-123')
  expect(chat.state().ready).toBe(true)
  await chat.send('hi')
  expect(got).toMatchObject({ provider: 'deepseek', model: 'deepseek-chat', key: 'sk-123', messages: [{ role: 'user', text: 'hi' }] })
  expect(chat.messages.map(m => [m.role, m.text])).toEqual([['user', 'hi'], ['assistant', 'Hello']])
  expect(chat.busy).toBe(false)
})

test('a failure shows its reason; stopping is not a failure', async () => {
  const { chat } = setup('claude-cli', async () => { throw new Error('claude: not logged in') })
  await chat.send('hi')
  expect(chat.error).toBe('claude: not logged in')
  expect(chat.messages.map(m => m.role)).toEqual(['user']) // no empty answer left behind

  const s = setup('claude-cli', a => new Promise((_, reject) => a.signal.addEventListener('abort', () => reject(new Error('killed')))))
  const p = s.chat.send('long one')
  s.chat.stop()
  await p
  expect(s.chat.error).toBeUndefined()
  expect(() => s.chat.setKey('claude-cli', 'x')).toThrow()
})

test('the CLIs get the conversation written out', () => {
  expect(transcript({ system: 'Be Pip.', messages: [{ role: 'user', text: 'a', at: 0 }, { role: 'assistant', text: 'b', at: 0 }, { role: 'user', text: 'c', at: 0 }] }))
    .toBe('Be Pip.\n\nUser: a\n\nYou: b\n\nUser: c\n\nYou:')
})

test('the CLI not being signed in offers its sign-in; other failures do not', async () => {
  const { chat } = setup('claude-cli', async () => { throw new Error('Claude Code: Not logged in · Please run /login') })
  await chat.send('hi')
  expect(chat.state()).toMatchObject({ signIn: true })
  const api = setup('deepseek', async () => { throw new Error('401: invalid key') })
  api.chat.setKey('deepseek', 'sk-1')
  await api.chat.send('hi')
  expect(api.chat.state().signIn).toBe(false)
})

test('a CLI that is not installed says so, not half a sentence', () => {
  expect(cliError('codex', 1, "'codex' is not recognized as an internal or external command,\r\noperable program or batch file.")).toBe('The codex command was not found: install it, or pick another provider.')
  expect(cliError('claude', 9009, '')).toContain('claude command was not found')
  expect(cliError('claude', 1, 'warn\nrate limited')).toBe('rate limited')
})

test('an error or a block inside a 200 stream is an error, not an empty answer', () => {
  expect(openaiEvent('{"choices":[{"delta":{"content":"Hi"}}]}')).toBe('Hi')
  expect(() => openaiEvent('{"error":{"message":"Rate limit reached"}}')).toThrow('Rate limit reached')
  expect(geminiEvent('{"candidates":[{"content":{"parts":[{"text":"a"},{"text":"b"}]}}]}')).toBe('ab')
  expect(() => geminiEvent('{"promptFeedback":{"blockReason":"SAFETY"}}')).toThrow(/would not answer this \(SAFETY\)/)
  expect(() => geminiEvent('{"candidates":[{"finishReason":"PROHIBITED_CONTENT"}]}')).toThrow(/stopped its answer/)
})

test('a question that hangs can be stopped, and an empty answer is an error', async () => {
  // a provider that never answers until it is told to stop (as a CLI resolves when ended)
  const { chat } = setup('claude-cli', a => new Promise(r => a.signal.addEventListener('abort', () => r())))
  const stop = new AbortController()
  const asked = chat.complete('sys', 'hello', stop.signal)
  stop.abort()
  await expect(asked).rejects.toThrow('Stopped.')
  const { chat: empty } = setup('claude-cli', async () => {})
  await expect(empty.complete('sys', 'hello')).rejects.toThrow(/sent no answer/)
})

test('the free AI: a limit says to wait, anything else says it is their side', () => {
  for (const s of [402, 429]) expect(freeError(s)).toMatch(/one answer a minute.*Settings/)
  for (const s of [400, 404, 503]) expect(freeError(s)).toMatch(new RegExp(`on its side right now \\(${s}\\).*Settings`))
})
