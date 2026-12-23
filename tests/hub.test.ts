import { afterEach, test, expect, vi } from 'vitest'
import { Hub, keyAnswer } from '../app/main/agents/hub'
/** Waits (up to 2 s) until ok() holds: no fixed sleeps that pass or fail by timing. */
const until = async (ok: () => boolean) => { for (let i = 0; i < 200 && !ok(); i++) await new Promise(r => setTimeout(r, 10)) }


const TOKEN = 'c'.repeat(48)
// a fresh port per test: fetch keeps sockets alive, and a POST on a socket the last server closed is not retried
let PORT = 47970
let hub: Hub | undefined
afterEach(() => { hub?.close(); PORT++ })

const url = (p: string) => `http://127.0.0.1:${PORT}${p}`
const post = (p: string, body: unknown, token = TOKEN) =>
  fetch(url(p), { method: 'POST', headers: { 'X-Pebble-Token': token }, body: JSON.stringify(body) })
const start = async (answerPermissions = true) => { hub = new Hub(TOKEN, { answerPermissions: () => answerPermissions }); await hub.listen(PORT); return hub }
const asked = (h: Hub) => new Promise<string>(r => h.once('question', r))

test('rejects a wrong token and bad bodies', async () => {
  await start()
  expect((await post('/hook', { session_id: 'x', hook_event_name: 'Stop' }, 'd'.repeat(48))).status).toBe(403)
  expect((await post('/hook', { nope: 1 })).status).toBe(400)
})

test('a permission is held until the island answers', async () => {
  const h = await start(), q = asked(h)
  const reply = post('/hook', { session_id: 's', hook_event_name: 'PermissionRequest', tool_name: 'Bash', tool_input: { command: 'ls' }, permission_suggestions: [{ type: 'addRules' }] })
  expect(await q).toBe('s')
  expect(h.sessions.get('s')?.ask).toMatchObject({ kind: 'permission', canAlways: true })
  h.answer('s', { kind: 'permission', choice: 'always' })
  expect(await (await reply).json()).toEqual({ hookSpecificOutput: { hookEventName: 'PermissionRequest', decision: { behavior: 'allow', updatedPermissions: [{ type: 'addRules' }] } } })
  expect(h.sessions.get('s')?.status).toBe('running')
  expect(h.sessions.get('s')?.ask).toBeUndefined()
})

test('AskUserQuestion is answered with the questions echoed back plus the answers', async () => {
  const h = await start(), q = asked(h)
  const input = { questions: [{ question: 'Which?', header: 'Pick', options: [{ label: 'A' }, { label: 'B' }], multiSelect: false }] }
  const reply = post('/hook', { session_id: 'q', hook_event_name: 'PermissionRequest', tool_name: 'AskUserQuestion', tool_input: input })
  await q
  expect(h.sessions.get('q')?.ask?.kind).toBe('question')
  h.answer('q', { kind: 'question', answers: { 'Which?': 'B' } })
  const body = await (await reply).json()
  expect(body.hookSpecificOutput.decision).toEqual({ behavior: 'allow', updatedInput: { ...input, answers: { 'Which?': 'B' } } })
})

test('a plan sent back carries your feedback; approving echoes the plan', async () => {
  const h = await start()
  let q = asked(h)
  let reply = post('/hook', { session_id: 'p', hook_event_name: 'PermissionRequest', tool_name: 'ExitPlanMode', tool_input: { plan: '# Plan' } })
  await q
  h.answer('p', { kind: 'plan', approve: false, feedback: 'use Mollie' })
  expect((await (await reply).json()).hookSpecificOutput.decision).toEqual({ behavior: 'deny', message: 'use Mollie' })
  q = asked(h)
  reply = post('/hook', { session_id: 'p', hook_event_name: 'PermissionRequest', tool_name: 'ExitPlanMode', tool_input: { plan: '# Plan' } })
  await q
  h.answer('p', { kind: 'plan', approve: true })
  expect((await (await reply).json()).hookSpecificOutput.decision).toEqual({ behavior: 'allow', updatedInput: { plan: '# Plan' } })
})

test('answered in the terminal: the next event releases the held request with no decision', async () => {
  const h = await start(), q = asked(h)
  const reply = post('/hook', { session_id: 't', hook_event_name: 'PermissionRequest', tool_name: 'Bash' })
  await q
  await post('/hook', { session_id: 't', hook_event_name: 'PostToolUse', tool_name: 'Bash' })
  expect(await (await reply).json()).toEqual({})
  expect(h.answer('t', { kind: 'permission', choice: 'allow' })).toBe(false)
})

test('with answering off, a permission gets no decision right away', async () => {
  const h = await start(false)
  const r = await post('/hook', { session_id: 's', hook_event_name: 'PermissionRequest', tool_name: 'Bash' })
  expect(await r.json()).toEqual({})
  expect(h.sessions.get('s')?.status).toBe('question')
})

test('reply: the Stop hook waits; your text wakes it; typing in the terminal ends the wait', async () => {
  const h = await start()
  await post('/hook', { session_id: 'r', hook_event_name: 'Stop', last_assistant_message: 'All done.' })
  expect(h.sessions.get('r')?.message).toBe('All done.')
  let wait = fetch(url('/wait?session=r'), { headers: { 'X-Pebble-Token': TOKEN } })
  await until(() => h.waiting('r'))
  expect(h.sessions.get('r')?.replyable).toBe(true)
  expect(h.reply('r', 'now add tests')).toBe(true)
  expect(await (await wait).json()).toEqual({ reply: 'now add tests' })
  expect(h.sessions.get('r')?.status).toBe('running')

  wait = fetch(url('/wait?session=r'), { headers: { 'X-Pebble-Token': TOKEN } })
  await until(() => h.waiting('r'))
  await post('/hook', { session_id: 'r', hook_event_name: 'UserPromptSubmit', prompt: 'typed here' })
  expect(await (await wait).json()).toEqual({})
  expect(h.sessions.get('r')?.replyable).toBe(false)
})

test('reply typed into the terminal by Pebble: the Stop hook lets go with nothing, so Claude hears it once, as you', async () => {
  const h = await start()
  await post('/hook', { session_id: 'y', hook_event_name: 'Stop', last_assistant_message: 'Shall I start?' })
  const wait = fetch(url('/wait?session=y'), { headers: { 'X-Pebble-Token': TOKEN } })
  await until(() => h.waiting('y'))
  expect(h.waiting('y')).toBe(true)
  expect(h.reply('y', 'yes, start it', true)).toBe(true)
  expect(await (await wait).json()).toEqual({ reply: '' })
  expect(h.sessions.get('y')).toMatchObject({ status: 'running', prompt: 'yes, start it' })
  expect(h.waiting('y')).toBe(false)
})

test('status line: usage for the ring, model and context per session, and the line to print', async () => {
  const h = await start()
  await post('/hook', { session_id: 'u', hook_event_name: 'UserPromptSubmit', prompt: 'x' })
  const r = await post('/status', { session_id: 'u', model: { display_name: 'Opus' }, context_window: { used_percentage: 41.6 }, rate_limits: { five_hour: { used_percentage: 23, resets_at: 1800000000 }, seven_day: { used_percentage: 61, resets_at: 1800500000 } } })
  expect(await r.text()).toBe('Opus · ctx 42% · 5h 23%')
  expect(h.usage.claude?.fiveHour).toEqual({ used: 23, resetsAt: 1800000000000 })
  expect(h.sessions.get('u')).toMatchObject({ model: 'Opus', context: 41.6 })
})

test('pebble ask waits for your answer; pebble notify shows a message', async () => {
  const h = await start(), q = asked(h)
  const reply = post('/ask', { question: 'Ship it?', options: ['Yes', 'No'], title: 'Deploy' })
  const id = await q
  expect(h.sessions.get(id)).toMatchObject({ agent: 'cli', project: 'Deploy', status: 'question' })
  h.answer(id, { kind: 'question', answers: { 'Ship it?': 'Yes' } })
  expect(await (await reply).json()).toEqual({ answer: 'Yes' })
  expect(h.sessions.has(id)).toBe(false)

  const notified = new Promise(r => h.once('notify', r))
  expect((await post('/notify', { text: 'Build done', title: 'CI' })).status).toBe(200)
  expect(await notified).toMatchObject({ title: 'CI', body: 'Build done' })
  expect(h.sessions.get('cli:CI')).toMatchObject({ status: 'done', detail: 'Build done' })
})

test('the window that runs a session is remembered for "jump to terminal"', async () => {
  const h = await start()
  await post('/window', { session_id: 'w', pid: 4242 })
  expect(h.sessions.get('w')?.windowPid).toBe(4242)
  await post('/hook', { session_id: 'w', hook_event_name: 'UserPromptSubmit', prompt: 'hi', cwd: 'C:\\code\\app' })
  expect(h.sessions.get('w')).toMatchObject({ windowPid: 4242, project: 'app' })
})

test('Ctrl+Alt+Y / N answer the newest permission or plan, never a question with choices', () => {
  const base = { agent: 'claude' as const, project: 'p', status: 'question' as const, detail: '', steps: [], files: [] }
  const permission = { ...base, id: 'old', at: 1, ask: { kind: 'permission' as const, tool: 'Bash', summary: 'Bash: npm test', input: {}, canAlways: true } }
  const plan = { ...base, id: 'new', at: 2, ask: { kind: 'plan' as const, input: {}, plan: 'x' } }
  const question = { ...base, id: 'newest', at: 3, ask: { kind: 'question' as const, input: {}, questions: [] } }
  expect(keyAnswer([permission, plan, question], true)).toEqual({ id: 'new', answer: { kind: 'plan', approve: true } })
  expect(keyAnswer([permission, question], false)).toEqual({ id: 'old', answer: { kind: 'permission', choice: 'deny' } })
  expect(keyAnswer([question], true)).toBeNull()
  expect(keyAnswer([], true)).toBeNull()
})

test('a malformed address is refused, not a crash', async () => {
  await start()
  const net = await import('node:net')
  const answer = await new Promise<string>(r => { const s = net.connect(PORT, '127.0.0.1', () => s.write('GET // HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n')); let b = ''; s.on('data', d => { b += d }).on('close', () => r(b)) })
  expect(answer).toContain('400')
})

test('another tool that ends meanwhile (a helper agent) leaves the question open; the asked one closes it', async () => {
  const h = await start(), q = asked(h)
  const input = { questions: [{ question: 'Which?', options: [{ label: 'A' }] }] }
  const reply = post('/hook', { session_id: 's', hook_event_name: 'PermissionRequest', tool_name: 'AskUserQuestion', tool_input: input })
  await q
  await post('/hook', { session_id: 's', hook_event_name: 'PreToolUse', tool_name: 'Read', tool_input: { file_path: 'a' } })
  await post('/hook', { session_id: 's', hook_event_name: 'PostToolUse', tool_name: 'Read', tool_input: { file_path: 'a' } })
  expect(h.sessions.get('s')).toMatchObject({ status: 'question', detail: expect.stringContaining('AskUserQuestion'), ask: { kind: 'question' } })
  await post('/hook', { session_id: 's', hook_event_name: 'PostToolUse', tool_name: 'AskUserQuestion', tool_input: { ...input, answers: { 'Which?': 'A' } } })
  expect(await (await reply).json()).toEqual({})
  expect(h.sessions.get('s')?.ask).toBeUndefined()
  // a permission: the same tool with another input is not the one that was asked
  const q2 = asked(h)
  const second = post('/hook', { session_id: 's', hook_event_name: 'PermissionRequest', tool_name: 'Bash', tool_input: { command: 'b' } })
  await q2
  await post('/hook', { session_id: 's', hook_event_name: 'PostToolUse', tool_name: 'Bash', tool_input: { command: 'a' } })
  expect(h.sessions.get('s')?.ask?.kind).toBe('permission')
  await post('/hook', { session_id: 's', hook_event_name: 'PostToolUse', tool_name: 'Bash', tool_input: { command: 'b' } })
  expect(await (await second).json()).toEqual({})
})

test('a script question nobody answered goes away with its wait', async () => {
  const h = await start(), q = asked(h)
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
  try {
    void post('/ask', { question: 'Ship?' }).catch(() => {})
    const id = await q
    vi.advanceTimersByTime(600_000)
    expect(h.sessions.has(id)).toBe(false)
  } finally { vi.useRealTimers() }
})
