import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import type Anthropic from '@anthropic-ai/sdk'
import { afterEach, expect, test, vi } from 'vitest'
import { futureTime, localTime, pipTools } from '../app/main/ai/actions'
import { Chat, withActions } from '../app/main/ai/chat'
import { anthropic, CARD_MS, MAX_ROUNDS, type Ask } from '../app/main/ai/providers'
import { MAX_CALLS, serveTools } from '../app/main/ai/tool-server'
import { emptyExtras, type Action, type ExtrasState } from '../app/shared/extras'

afterEach(() => { vi.useRealTimers() })

/** The extras, as far as the tools need them. */
function pebble() {
  const s: ExtrasState = { ...emptyExtras(), volume: { level: 40, muted: false }, media: { app: 'x', title: 'Song', artist: 'Band', album: '', playing: true, positionMs: 0, durationMs: 1, updatedAt: 0, canSeek: true, canNext: true, canPrevious: true } }
  const acts: Action[] = []
  let id = 0
  const act = async (a: Action) => {
    acts.push(a)
    if (a.do === 'timer.start') s.timers = [...s.timers, { id: `t${++id}`, name: a.name, endsAt: Date.now() + a.seconds * 1000 }]
    if (a.do === 'timer.stop') s.timers = s.timers.filter(t => t.id !== a.id)
    if (a.do === 'todo.add') s.todos = [{ id: `d${++id}`, text: a.text, at: 0, done: false, due: a.due, daily: a.daily }, ...s.todos]
    if (a.do === 'todo.remove') s.todos = s.todos.filter(t => t.id !== a.id)
    if (a.do === 'todo.toggle') s.todos = s.todos.map(t => (t.id === a.id ? { ...t, done: true } : t))
    if (a.do === 'notes.save') s.notes = a.notes
    if (a.do === 'focus.start') s.focus = { seconds: a.seconds, endsAt: Date.now() + a.seconds * 1000 }
    if (a.do === 'focus.stop') s.focus = null
  }
  const tools = pipTools({ state: () => s, act, sessions: () => [], widgets: () => [] })
  const run = async (name: string, input: unknown = {}) => tools.find(t => t.name === name)!.prepare(input).run()
  return { s, acts, tools, run }
}

test('times are local, real and still to come', () => {
  const now = new Date(2026, 11, 22, 10, 15).getTime()
  expect(localTime(now)).toBe('2026-12-22T10:15')
  expect(futureTime('2026-12-22T18:00', now)).toBe(new Date(2026, 11, 22, 18).getTime())
  expect(() => futureTime('2026-12-22T10:00', now)).toThrow('has passed')
  for (const bad of ['2026-02-30T10:00', '6pm', '2027-01-01T10:00Z']) expect(() => futureTime(bad, now)).toThrow('not a local time')
})

test('each addition can be undone; an undo never takes your later changes with it', async () => {
  const p = pebble()
  const timer = await p.run('start_timer', { seconds: 600, name: 'pasta' }), task = await p.run('add_task', { text: 'Call Sam', at: '2099-01-01T18:00' }), note = await p.run('add_note', { text: 'hello' })
  expect(p.s.todos[0]).toMatchObject({ text: 'Call Sam', due: new Date(2099, 0, 1, 18).getTime() })
  expect(await timer.undo!()).toBe(true); expect(await timer.undo!()).toBe(false)
  expect(await task.undo!()).toBe(true)
  p.s.notes = [{ ...p.s.notes[0]!, text: 'hello, and more of mine' }]
  expect(await note.undo!()).toBe(false)
  expect([p.s.timers.length, p.s.todos.length, p.s.notes.length]).toEqual([0, 0, 1])
  await (await p.run('set_volume', { level: 10 })).undo!()
  expect(p.acts.at(-1)).toEqual({ do: 'volume', volume: 40, muted: false })
})

test('what cannot be done is said, never claimed: full lists, wrong values, nothing playing', async () => {
  const p = pebble()
  for (let i = 0; i < 10; i++) await p.run('start_timer', { seconds: 60 })
  await expect(p.run('start_timer', { seconds: 60 })).rejects.toThrow('10 timers')
  p.s.todos = Array.from({ length: 100 }, (_, i) => ({ id: `x${i}`, text: 'a', at: 0, done: false }))
  p.s.notes = Array.from({ length: 50 }, (_, i) => ({ id: `n${i}`, text: 'a', at: 0 }))
  const before = p.acts.length
  await expect(p.run('add_task', { text: 'one more' })).rejects.toThrow('full')
  await expect(p.run('add_note', { text: 'one more' })).rejects.toThrow('full')
  await expect(p.run('add_task', { text: 'a', daily: true })).rejects.toThrow('needs a time')
  await expect(p.run('set_volume', { level: 400 })).rejects.toThrow()
  await expect(p.run('set_volume', {})).rejects.toThrow()
  await expect(p.run('stop_timer', { id: 'nope' })).rejects.toThrow('no timer')
  await expect(p.run('focus', { action: 'pause' })).rejects.toThrow('no focus round')
  p.s.media = null
  await expect(p.run('control_music', { action: 'pause' })).rejects.toThrow('nothing plays')
  expect(p.acts.length).toBe(before)
})

test('play and pause say so when it is that way already', async () => {
  const p = pebble()
  expect((await p.run('control_music', { action: 'play' })).label).toBeUndefined()
  expect(p.acts).toEqual([])
  p.s.media!.playing = false
  await p.run('control_music', { action: 'play' })
  expect(p.acts).toEqual([{ do: 'media', action: 'toggle' }])
})

function chatWith(p: ReturnType<typeof pebble>, ask: (a: Ask) => Promise<void>, provider: 'anthropic' | 'claude-cli' | 'free' = 'anthropic') {
  const vault = { encrypt: (s: string) => s, decrypt: (s: string) => s }
  return new Chat(fs.mkdtempSync(path.join(os.tmpdir(), 'pebble-act-')), vault, () => ({ provider, model: '' }), ask, () => p.tools)
}
const card = (c: Chat) => c.messages.at(-1)?.actions?.find(d => d.state === 'waiting')

test('removing asks first: yes does it, no, Stop and silence do not', async () => {
  for (const how of ['yes', 'no', 'stop', 'silence'] as const) {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
    const p = pebble()
    await p.run('start_timer', { seconds: 600, name: 'pasta' })
    let told = ''
    const chat = chatWith(p, async a => { told = (await a.use!('stop_timer', { id: 't1' })).text; a.onText('ok') })
    const sent = chat.send('stop the pasta timer')
    await vi.waitFor(() => expect(card(chat)).toBeTruthy())
    expect(p.s.timers.length).toBe(1)
    if (how === 'stop') chat.stop()
    else if (how === 'silence') vi.advanceTimersByTime(CARD_MS)
    else chat.answer(card(chat)!.id, how === 'yes')
    await sent
    expect(p.s.timers.length, how).toBe(how === 'yes' ? 0 : 1)
    expect(chat.messages.at(-1)!.actions![0]!.state).toBe(how === 'yes' ? 'done' : 'declined')
    if (how !== 'yes') expect(told).toContain('did not agree')
    vi.useRealTimers()
  }
})

test('undo works once, and the next message tells the AI', async () => {
  const p = pebble()
  const asks: Ask[] = []
  const chat = chatWith(p, async a => { asks.push(a); if (asks.length === 1) await a.use!('start_timer', { seconds: 60 }); a.onText('ok') })
  await chat.send('a minute')
  const id = chat.messages.at(-1)!.actions![0]!.id
  await chat.undo(id); await chat.undo(id)
  expect(p.s.timers).toEqual([])
  expect(p.acts.filter(a => a.do === 'timer.stop').length).toBe(1)
  await chat.send('make it two')
  expect(asks[1]!.messages.at(-1)!.text).toMatch(/^\[What Pebble did.*Started timer for 60 seconds.*\(undone\)\]\n\nmake it two$/)
  expect(chat.messages.at(-2)!.text).toBe('make it two') // you see only your words
})

test('done without a word is kept, and never sent as an empty message', async () => {
  const p = pebble()
  const chat = chatWith(p, async a => { await a.use!('start_timer', { seconds: 60 }) })
  await chat.send('a minute')
  expect(chat.error).toBeUndefined()
  expect(chat.messages.at(-1)!.actions!.length).toBe(1)
  expect(withActions(chat.messages).every(m => m.text)).toBe(true)
})

test('only the providers that can act get the tools', async () => {
  const p = pebble()
  let got: Ask | undefined
  await chatWith(p, async a => { got = a; a.onText('hi') }, 'free').send('hi')
  expect(got!.tools).toBeUndefined()
  expect(got!.system).not.toContain('your tools')
  expect(got!.system).toMatch(/It is \w+ \d{4}-\d\d-\d\dT\d\d:\d\d/)
})

/** An Anthropic client that answers with these messages, one per request. */
function fake(replies: (n: number) => { stop_reason: string; content: unknown[] }) {
  const sent: Anthropic.MessageCreateParams[] = []
  const client = {
    models: { retrieve: async () => ({ max_tokens: 1000 }) },
    messages: { stream: (b: Anthropic.MessageCreateParams) => {
      sent.push({ ...b, messages: [...b.messages] })
      const r = replies(sent.length)
      return { async *[Symbol.asyncIterator]() { for (const c of r.content as { type: string; text: string }[]) if (c.type === 'text') yield { type: 'content_block_delta', delta: { type: 'text_delta', text: c.text } } }, finalMessage: async () => r }
    } }
  } as unknown as Anthropic
  return { sent, client }
}
const use = (id: string) => ({ type: 'tool_use', id, name: 'start_timer', input: { seconds: 60 } })
const asking = (o: Partial<Ask>): Ask => ({ provider: 'anthropic', model: 'm' + Math.random(), system: '', messages: [{ role: 'user', text: 'x', at: 0 }], sandbox: '', signal: new AbortController().signal, onText() {}, tools: pebble().tools, ...o })

test('the loop: two at once, results in one message, thinking goes back unchanged', async () => {
  const thinking = { type: 'thinking', thinking: '', signature: 'sig' }
  const f = fake(n => (n === 1 ? { stop_reason: 'tool_use', content: [thinking, { type: 'text', text: 'One moment.' }, use('a'), use('b')] } : { stop_reason: 'end_turn', content: [{ type: 'text', text: 'Done.' }] }))
  let text = '', calls = 0
  await anthropic(asking({ onText: t => { text += t }, use: async () => (++calls === 1 ? { text: 'ok' } : { text: 'Not done', error: true }) }), f.client)
  expect(text).toBe('One moment.\n\nDone.')
  expect(f.sent[1]!.messages[1]!.content).toContain(thinking)
  expect(f.sent[1]!.messages[2]!.content).toMatchObject([{ tool_use_id: 'a', content: 'ok' }, { tool_use_id: 'b', is_error: true }])
})

test('the loop ends: after 8 rounds, on Stop, and a cut-off call is never run', async () => {
  const f = fake(() => ({ stop_reason: 'tool_use', content: [use('a')] }))
  let calls = 0
  await anthropic(asking({ use: async () => { calls++; return { text: 'ok' } } }), f.client)
  expect(calls).toBe(MAX_ROUNDS)
  expect(f.sent.length).toBe(MAX_ROUNDS + 1)
  expect(f.sent.at(-1)!.tool_choice).toEqual({ type: 'none' })

  const stop = new AbortController(), g = fake(() => ({ stop_reason: 'tool_use', content: [use('a'), use('b')] }))
  calls = 0
  await anthropic(asking({ signal: stop.signal, use: async () => { calls++; stop.abort(); return { text: '' } } }), g.client)
  expect([calls, g.sent.length]).toEqual([1, 1])

  calls = 0
  await anthropic(asking({ use: async () => { calls++; return { text: '' } } }), fake(() => ({ stop_reason: 'max_tokens', content: [use('a')] })).client)
  expect(calls).toBe(0)
})

const rpc = (s: { url: string; key: string }, method: string, params: unknown = {}, o: { key?: string; signal?: AbortSignal } = {}) =>
  fetch(s.url, { method: 'POST', signal: o.signal, headers: { authorization: `Bearer ${o.key ?? s.key}` }, body: JSON.stringify({ jsonrpc: '2.0', id: 1, method, params }) })

test('the tool server for a CLI: its own key, the tools, how a call went, and an end', async () => {
  let calls = 0
  const s = await serveTools({ tools: pebble().tools, use: async name => { calls++; return name === 'bad' ? { text: 'Not done', error: true } : { text: 'ok' } } })
  const other = await serveTools({ tools: [], use: async () => ({ text: '' }) })
  try {
    expect((await rpc(s, 'tools/call', { name: 'start_timer' }, { key: other.key })).status).toBe(403)
    expect((await rpc(s, 'tools/call', { name: 'start_timer' }, { key: '' })).status).toBe(403)
    expect(calls).toBe(0)
    const list = (await (await rpc(s, 'tools/list')).json()).result.tools
    expect(list.map((t: { name: string }) => t.name)).toContain('add_task')
    expect(list[0].inputSchema.type).toBe('object')
    expect((await (await rpc(s, 'tools/call', { name: 'start_timer', arguments: {} })).json()).result).toEqual({ content: [{ type: 'text', text: 'ok' }], isError: false })
    expect((await (await rpc(s, 'tools/call', { name: 'bad' })).json()).result.isError).toBe(true)
    expect((await (await rpc(s, 'nope')).json()).error.code).toBe(-32601)
    for (let i = 0; i < MAX_CALLS; i++) await (await rpc(s, 'tools/call', { name: 'start_timer' })).json()
    expect(calls).toBe(MAX_CALLS)
  } finally { s.close(); other.close() }
  await expect(rpc(s, 'ping')).rejects.toThrow() // gone with the answer
})

test('a CLI that stops waiting takes its card away: a late yes does nothing', async () => {
  const p = pebble()
  await p.run('start_timer', { seconds: 600, name: 'pasta' })
  const chat = chatWith(p, async a => {
    const s = await serveTools(a), stop = new AbortController()
    const call = rpc(s, 'tools/call', { name: 'stop_timer', arguments: { id: 't1' } }, { signal: stop.signal }).catch(() => {})
    await vi.waitFor(() => expect(card(chat)).toBeTruthy())
    const id = card(chat)!.id
    stop.abort()
    await call
    await vi.waitFor(() => expect(card(chat)).toBeUndefined())
    chat.answer(id, true)
    s.close()
  }, 'claude-cli')
  await chat.send('stop the pasta timer')
  expect(p.s.timers.length).toBe(1)
  expect(chat.messages.at(-1)!.actions![0]!.state).toBe('declined')
})
