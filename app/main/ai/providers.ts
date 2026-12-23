import { spawn } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import fs from 'node:fs'
import path from 'node:path'
import Anthropic from '@anthropic-ai/sdk'
import type { ChatMessage, ProviderId } from '../../shared/chat'
import type { Tool } from './actions'
import { serveTools } from './tool-server'

export interface Ask {
  provider: ProviderId
  model: string
  key?: string
  system: string
  messages: ChatMessage[]
  /** an empty folder the CLIs run in (they get no project to look at) */
  sandbox: string
  signal: AbortSignal
  onText(delta: string): void
  /** what Pip can do (actions.ts); use() does one and says how it went; gone: nobody waits for it any more */
  tools?: Pick<Tool, 'name' | 'description' | 'schema'>[]
  use?(name: string, input: unknown, gone?: AbortSignal): Promise<{ text: string; error?: boolean }>
}

/** a card with no answer counts as no after this long */
export const CARD_MS = 120_000

/** so many times may the AI act before it has to answer */
export const MAX_ROUNDS = 8

/** A message as text: a window you showed comes first, with what OCR read on it (models that cannot see images get only this). */
export function textOf(m: ChatMessage, note = ''): string {
  if (!m.look) return m.text
  const seen = `[I am showing you a window: "${m.look.title}" (${m.look.process}).${note}` + (m.look.text ? ` Its text, read by OCR:\n${m.look.text.slice(0, 6000)}` : '') + ']'
  return `${seen}\n\n${m.text}`
}

const png = (a: Ask, m: ChatMessage) => fs.readFileSync(path.join(a.sandbox, m.look!.image)).toString('base64')

/** Streams one answer; resolves when it is complete. */
export function ask(a: Ask): Promise<void> {
  switch (a.provider) {
    case 'free': return openaiCompatible(a, FREE_URL, false) // text only: a window you show goes as its OCR text
    case 'anthropic': return anthropic(a)
    case 'openai': return openaiCompatible(a, 'https://api.openai.com/v1', true)
    case 'deepseek': return openaiCompatible(a, 'https://api.deepseek.com', false) // text only: it gets the OCR text
    case 'gemini': return gemini(a)
    case 'claude-cli': return claudeCli(a)
    case 'codex-cli': return codexCli(a)
  }
}

/** What a model takes, from Anthropic's own model list (asked once per model): older ones reject effort or 64k tokens. */
const limits = new Map<string, Promise<{ maxTokens: number; effort: boolean }>>()
function limitsOf(client: Anthropic, model: string) {
  let l = limits.get(model)
  if (!l) {
    l = client.models.retrieve(model).then(
      m => ({ maxTokens: Math.min(64000, m.max_tokens ?? 64000), effort: m.capabilities?.effort?.low?.supported === true }),
      () => { limits.delete(model); return { maxTokens: 64000, effort: true } } // not known now: as before, and asked again next time
    )
    limits.set(model, l)
  }
  return l
}

export async function anthropic(a: Ask, client = new Anthropic({ apiKey: a.key })) {
  const { maxTokens, effort } = await limitsOf(client, a.model)
  const messages: Anthropic.MessageParam[] = a.messages.map(m => ({
    role: m.role,
    content: m.look ? [{ type: 'image' as const, source: { type: 'base64' as const, media_type: 'image/png' as const, data: png(a, m) } }, { type: 'text' as const, text: textOf(m) }] : m.text
  }))
  const tools = a.tools?.map(t => ({ name: t.name, description: t.description, input_schema: t.schema as Anthropic.Tool.InputSchema }))
  let said = false
  for (let round = 0; ; round++) {
    const stream = client.messages.stream({
      model: a.model, max_tokens: maxTokens, system: a.system, messages,
      ...(effort ? { output_config: { effort: 'low' as const } } : {}), // chat: quick answers, where the model takes it
      ...(tools?.length ? { tools, ...(round >= MAX_ROUNDS ? { tool_choice: { type: 'none' as const } } : {}) } : {})
    }, { signal: a.signal })
    let first = true
    for await (const e of stream) if (e.type === 'content_block_delta' && e.delta.type === 'text_delta') {
      a.onText((first && said ? '\n\n' : '') + e.delta.text)
      first = false; said = true
    }
    const done = await stream.finalMessage()
    if (done.stop_reason === 'refusal') throw new Error('Claude declined to answer this one.')
    if (done.stop_reason !== 'tool_use' || !a.use || round >= MAX_ROUNDS) return
    // one after the other: a card may wait for you, and Stop ends the rest
    const results: Anthropic.ToolResultBlockParam[] = []
    for (const b of done.content) if (b.type === 'tool_use') {
      const r = await a.use(b.name, b.input)
      if (a.signal.aborted) return
      results.push({ type: 'tool_result', tool_use_id: b.id, content: r.text, is_error: r.error })
    }
    messages.push({ role: 'assistant', content: done.content }, { role: 'user', content: results }) // its thinking goes back unchanged
  }
}

/** Server-sent events: calls on() with each `data:` payload. */
async function sse(res: Response, on: (data: string) => void) {
  if (!res.ok) throw new Error(`${res.status}: ${(await res.text()).slice(0, 300)}`)
  const reader = res.body!.pipeThrough(new TextDecoderStream()).getReader()
  let buf = ''
  for (;;) {
    const { value, done } = await reader.read()
    if (done) break
    buf += value
    const lines = buf.split('\n')
    buf = lines.pop()!
    try { for (const l of lines) if (l.startsWith('data:')) { const d = l.slice(5).trim(); if (d && d !== '[DONE]') on(d) } }
    catch (err) { reader.cancel().catch(() => {}); throw err } // an error in the stream ends it
  }
}

/** An error sent inside a 200 stream (rate limits, quotas: the free AI, DeepSeek, OpenRouter), as the error it is. */
export function openaiEvent(d: string): string {
  const j = JSON.parse(d)
  if (j.error) throw new Error(typeof j.error === 'string' ? j.error : j.error.message ?? JSON.stringify(j.error))
  return j.choices?.[0]?.delta?.content ?? ''
}

const BLOCKED = ['SAFETY', 'BLOCKLIST', 'PROHIBITED_CONTENT', 'SPII', 'RECITATION']
/** Gemini's text in one event; a blocked question or answer is an error, not silence. */
export function geminiEvent(d: string): string {
  const j = JSON.parse(d), c = j.candidates?.[0]
  if (j.error) throw new Error(j.error.message ?? JSON.stringify(j.error))
  if (j.promptFeedback?.blockReason) throw new Error(`Gemini would not answer this (${j.promptFeedback.blockReason}).`)
  if (BLOCKED.includes(c?.finishReason)) throw new Error(`Gemini stopped its answer (${c.finishReason}).`)
  return (c?.content?.parts ?? []).map((p: { text?: string }) => p.text ?? '').join('')
}

/** The free service said no: it is limited (one answer at a time, about one a minute per network) or down; with the way out. */
export const freeError = (status: number) => (status === 402 || status === 429
  ? 'The free AI gives about one answer a minute. Wait a minute and try again'
  : `The free AI has a problem on its side right now (${status}). Try again later`) + ', or pick your own Claude, ChatGPT or an API key in Settings → Pip\'s chat.'

const FREE_URL = 'https://text.pollinations.ai/openai'

async function openaiCompatible(a: Ask, base: string, vision: boolean) {
  const res = await fetch(`${base}/chat/completions`, {
    method: 'POST', signal: a.signal,
    headers: { 'content-type': 'application/json', ...(a.key ? { authorization: `Bearer ${a.key}` } : {}) },
    body: JSON.stringify({ model: a.model, stream: true, messages: [{ role: 'system', content: a.system }, ...a.messages.map(m => ({
      role: m.role,
      content: m.look && vision ? [{ type: 'text', text: textOf(m) }, { type: 'image_url', image_url: { url: `data:image/png;base64,${png(a, m)}` } }] : textOf(m)
    }))] })
  })
  if (base === FREE_URL && !res.ok) throw new Error(freeError(res.status))
  await sse(res, d => { const t = openaiEvent(d); if (t) a.onText(t) })
}

async function gemini(a: Ask) {
  const res = await fetch(`https://generativelanguage.googleapis.com/v1beta/models/${encodeURIComponent(a.model)}:streamGenerateContent?alt=sse`, {
    method: 'POST', signal: a.signal,
    headers: { 'content-type': 'application/json', 'x-goog-api-key': a.key ?? '' },
    body: JSON.stringify({
      systemInstruction: { parts: [{ text: a.system }] },
      contents: a.messages.map(m => ({ role: m.role === 'assistant' ? 'model' : 'user', parts: m.look ? [{ inlineData: { mimeType: 'image/png', data: png(a, m) } }, { text: textOf(m) }] : [{ text: m.text }] }))
    })
  })
  await sse(res, d => { const t = geminiEvent(d); if (t) a.onText(t) })
}

/** The CLIs take one prompt: the conversation so far, written out. */
export function transcript(a: Pick<Ask, 'system' | 'messages'>, note = ''): string {
  const turns = a.messages.map(m => `${m.role === 'user' ? 'User' : 'You'}: ${textOf(m, m.look && note ? note.replace('{file}', m.look.image) : '')}`).join('\n\n')
  return `${a.system}\n\n${turns}\n\nYou:`
}

/** Why a CLI stopped: its last error line, or that it isn't installed (cmd's 9009, "…is not recognized as…"). */
export function cliError(cmd: string, code: number | null, err: string): string {
  if (code === 9009 || /is not recognized as an internal or external command/i.test(err)) return `The ${cmd} command was not found: install it, or pick another provider.`
  return err.trim().split('\n').pop() || `${cmd} stopped (${code})`
}

/** Runs a CLI with the prompt on stdin, handing each stdout line to onLine. */
function run(a: Ask, cmd: string, args: string[], onLine: (l: string) => void, note = ''): Promise<void> {
  return new Promise((resolve, reject) => {
    if (a.signal.aborted) return resolve() // stopped while it was being prepared
    // shell: the CLIs are .cmd shims on Windows; the arguments are fixed, the prompt goes through stdin
    const p = spawn(cmd, args, { cwd: a.sandbox, shell: true, windowsHide: true, env: { ...process.env, PEBBLE_CHAT: '1' } })
    let buf = '', err = ''
    p.stdout.setEncoding('utf8').on('data', (c: string) => { buf += c; const ls = buf.split('\n'); buf = ls.pop()!; ls.forEach(l => l.trim() && onLine(l)) })
    p.stderr.setEncoding('utf8').on('data', (c: string) => { err = (err + c).slice(-2000) })
    p.on('error', reject)
    p.on('close', code => { if (buf.trim()) onLine(buf); code === 0 || a.signal.aborted ? resolve() : reject(new Error(cliError(cmd, code, err))) })
    // with shell:true p is cmd.exe and the CLI its child: end the whole tree, and stop waiting for its pipe to close
    a.signal.addEventListener('abort', () => {
      p.stdout.removeAllListeners('data')
      if (p.pid) spawn('taskkill', ['/T', '/F', '/PID', String(p.pid)], { windowsHide: true }).on('error', () => p.kill())
      else p.kill()
      resolve()
    })
    p.stdin.on('error', () => {}) // a CLI that ended before reading: its exit code and stderr say why
    p.stdin.end(transcript(a, note))
  })
}

async function claudeCli(a: Ask) {
  // its own settings: Pebble's hooks stay off, or this chat would show up as an agent session
  const settings = path.join(a.sandbox, 'pebble-chat-settings.json')
  fs.writeFileSync(settings, JSON.stringify({ disableAllHooks: true, permissions: { deny: ['Bash', 'Edit', 'Write', 'NotebookEdit', 'WebFetch', 'WebSearch'] } }))
  let streamed = false, failed = ''
  const server = a.tools?.length && a.use ? await serveTools(a) : null
  const mcp = path.join(a.sandbox, `tools-${randomUUID()}.json`)
  try {
    // timeout: a card may wait for you longer than the minute Claude Code gives a tool by itself
    if (server) fs.writeFileSync(mcp, JSON.stringify({ mcpServers: { pebble: { type: 'http', url: server.url, headers: { Authorization: `Bearer ${server.key}` }, timeout: CARD_MS + 60_000 } } }), { mode: 0o600 })
    // of its own tools only Read, for the picture of a window you show
    await run(a, 'claude', ['-p', '--output-format', 'stream-json', '--verbose', '--include-partial-messages', '--strict-mcp-config', '--settings', `"${settings}"`,
      '--tools', 'Read', ...(server ? ['--mcp-config', `"${mcp}"`, '--allowedTools', 'mcp__pebble'] : []), ...(a.model ? ['--model', a.model] : [])], l => {
      let e: Record<string, any>
      try { e = JSON.parse(l) } catch { return }
      if (e.type === 'stream_event' && e.event?.type === 'content_block_start' && e.event.content_block?.type === 'text' && streamed) a.onText('\n\n') // more words after it did something
      else if (e.type === 'stream_event' && e.event?.type === 'content_block_delta' && e.event.delta?.type === 'text_delta') { streamed = true; a.onText(e.event.delta.text) }
      else if (e.type === 'result' && e.is_error) failed = `Claude Code: ${e.result ?? 'failed'}` // e.g. "Not logged in · Please run /login"
      else if (e.type === 'result' && !streamed && typeof e.result === 'string') a.onText(e.result)
    }, ' A screenshot of it is the file {file} in the current folder: look at it.').catch(err => { throw failed ? new Error(failed) : err })
  } finally {
    server?.close()
    fs.rmSync(mcp, { force: true })
  }
  if (failed) throw new Error(failed)
}

function codexCli(a: Ask) {
  // codex exec prints whole messages, not pieces: the answer arrives at once
  const look = a.messages.at(-1)?.look // the newest window goes along as a picture
  return run(a, 'codex', ['exec', '--json', '--sandbox', 'read-only', '--skip-git-repo-check', '-c', 'notify=[]', ...(a.model ? ['-m', a.model] : []),
    ...(look ? ['--image', look.image] : []), '-'], l => {
    let e: Record<string, any>
    try { e = JSON.parse(l) } catch { return }
    const item = e.item ?? e.msg
    if (e.type === 'item.completed' && item?.type === 'agent_message' && typeof item.text === 'string') a.onText(item.text)
  }, ' A screenshot of it is attached.')
}
