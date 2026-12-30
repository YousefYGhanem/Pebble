// The extras as the island drives them, with Windows' clipboard and the native helper faked.
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { EventEmitter } from 'node:events'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'

const board = vi.hoisted(() => ({ text: '', picture: '' }))
vi.mock('electron', () => {
  const image = (data: string) => ({ isEmpty: () => false, getSize: () => ({ width: 10, height: 10 }), resize: () => ({ toJPEG: () => Buffer.from(data) }), toPNG: () => Buffer.from(data) })
  return {
    app: {}, screen: {}, shell: {}, ClipboardItem: class {},
    nativeImage: { createFromBuffer: (b: Buffer) => image(b.toString()) },
    clipboard: {
      has: async (f: string) => f === 'image/png' && !!board.picture,
      readText: async () => board.text,
      writeText: async (t: string) => { board.text = t },
      read: async () => [{ types: ['image/png'], getType: async () => new Blob([board.picture]) }]
    }
  }
})
import { Extras, validAction } from '../app/main/extras'
import { DEFAULTS } from '../app/shared/settings'

let dir = ''
beforeEach(() => { dir = fs.mkdtempSync(path.join(os.tmpdir(), 'pebble-extras-')); board.text = board.picture = '' })
afterEach(() => { vi.useRealTimers() })
const settle = () => new Promise(r => setTimeout(r, 20))

function start() {
  const settings = structuredClone(DEFAULTS)
  settings.clipboard.enabled = settings.music.enabled = settings.music.lyrics = true
  const native = Object.assign(new EventEmitter(), { available: true, watch: () => {}, request: async (what: string) => (what === 'media.art' ? 'art' : []) })
  const x = new Extras(dir, native as never, () => settings)
  x.start()
  let seq = 0
  const copy = async (text: string, picture = '') => { board.text = text; board.picture = picture; native.emit('audio', { volume: 1, muted: false, clip: ++seq }); await settle() }
  return { x, native, settings, copy, texts: () => x.state.clipboard.map(c => c.text || 'picture') }
}

test('a long copy comes back from the list whole', async () => {
  const { x, copy } = start()
  const long = 'a'.repeat(4999) + 'the end'.repeat(500)
  await copy(long)
  await copy('other')
  await x.act({ do: 'clip.copy', id: x.state.clipboard[1]!.id })
  expect(board.text === long).toBe(true)
})

test('copying a pinned text again keeps its pin', async () => {
  const { x, copy } = start()
  await copy('address')
  await x.act({ do: 'clip.pin', id: x.state.clipboard[0]!.id })
  await copy('b'); await copy('address')
  expect(x.state.clipboard.map(c => [c.text, !!c.pinned])).toEqual([['address', true], ['b', false]])
})

test('what you removed, or copied before a picture, is listed again when you copy it again', async () => {
  const { x, copy, texts } = start()
  await copy('a')
  await x.act({ do: 'clip.remove', id: x.state.clipboard[0]!.id })
  await copy('a')
  expect(texts()).toEqual(['a'])
  await copy('', 'png'); await copy('a')
  expect(texts()).toEqual(['a', 'picture'])
  await x.act({ do: 'clip.clear' })
  await copy('', 'png')
  expect(texts()).toEqual(['picture'])
})

test('music switched off and on during a song has its cover and lyrics again', async () => {
  const { x, native, settings } = start()
  const lines = [{ t: 0, text: 'la' }]
  ;(x as unknown as { lyrics: { get: () => Promise<unknown> } }).lyrics.get = async () => lines
  const song = { app: 'a', title: 'Song', artist: 'Band', album: '', playing: true }
  native.emit('media', song); await settle()
  expect([x.state.art, x.state.lyrics]).toEqual(['art', lines])
  settings.music.enabled = false; x.applySettings()
  settings.music.enabled = true; x.applySettings()
  native.emit('media', song); await settle()
  expect([x.state.art, x.state.lyrics]).toEqual(['art', lines])
  settings.music.lyrics = false; x.applySettings()
  expect(x.state.lyrics).toBeNull()
  settings.music.lyrics = true; x.applySettings(); await settle()
  expect(x.state.lyrics).toEqual(lines)
})

test('a full task list drops an old finished task, never an open one', async () => {
  const { x } = start()
  for (let i = 0; i < 100; i++) await x.act({ do: 'todo.add', text: `t${i}` })
  await x.act({ do: 'todo.add', text: 'one more' })
  expect([x.state.todos.length, x.state.todos.at(-1)!.text]).toEqual([100, 't0'])
  await x.act({ do: 'todo.toggle', id: x.state.todos[50]!.id })
  const done = x.state.todos[50]!.text
  await x.act({ do: 'todo.add', text: 'one more' })
  expect(x.state.todos.length).toBe(100)
  expect(x.state.todos[0]!.text).toBe('one more')
  expect(x.state.todos.some(t => t.text === done)).toBe(false)
})

test('"Done" on a reminder never reopens a task you ticked already', async () => {
  const { x } = start()
  await x.act({ do: 'todo.add', text: 'call' })
  const id = x.state.todos[0]!.id
  await x.act({ do: 'todo.done', id }); await x.act({ do: 'todo.done', id })
  expect(x.state.todos[0]!.done).toBe(true)
})

test('a notes file that cannot be read is kept aside before anything saves over it', async () => {
  fs.writeFileSync(path.join(dir, 'notes.json'), '[{"id":"1","text":"keep me",')
  const { x } = start()
  await x.act({ do: 'notes.save', notes: [] })
  const aside = fs.readdirSync(dir).find(f => f.startsWith('notes.broken-'))!
  expect(fs.readFileSync(path.join(dir, aside), 'utf8')).toContain('keep me')
})

test('the end of a break is told as a break', async () => {
  vi.useFakeTimers()
  const { x } = start()
  const ends: unknown[] = []
  x.on('focus-done', (...a) => ends.push(a))
  await x.act({ do: 'focus.start', seconds: 5, break: true })
  vi.advanceTimersByTime(6000)
  expect(ends).toEqual([[5, true]])
})

test('a long clipboard tool result can be copied', () => {
  expect(validAction({ do: 'quick.copy', text: 'x'.repeat(200_000) })).toBe(true)
})
