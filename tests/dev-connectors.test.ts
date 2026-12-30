import { createRequire } from 'node:module'
import fs from 'node:fs'
import { test, expect, vi } from 'vitest'
import { isShared, listeners } from '../app/main/connectors/ports'
import { wordsOf } from '../app/shared/i18n'
import { makeApi, startPlugin, type ToMain } from '../app/main/connectors/runner'
import { manifestSchema } from '../app/shared/connectors'

// the built-in connectors' own logic (they run in the connector sandbox; their helpers are exported for this)
const require = createRequire(import.meta.url)
const { ciState } = require('../plugins/github/index.js') as { ciState: (runs: { status: string; conclusion: string | null }[]) => { total: number; done: number; failed: number; running: boolean } }
const { buttonsFor } = require('../plugins/github/index.js') as { buttonsFor: (pr: object) => { id: string }[] }
const { ports } = require('../plugins/localhost/index.js') as { ports: (list: unknown[]) => number[] }
const countdowns = require('../plugins/countdowns/index.js') as { parse: (l: string[]) => { name: string; at: number }[]; left: (at: number, now: number) => [string, number?] }
const { crossed } = require('../plugins/watch/index.js') as { crossed: (before: unknown, value: unknown, above: unknown, below: unknown) => string | null }

test('countdowns: "Name: date [time]" lines, soonest first, in whole days', () => {
  const list = countdowns.parse(['Eid: 2027-03-10', 'Launch: 2026-12-01 09:00', 'nonsense', 'Trip - 2026-11-20'])
  expect(list.map(d => d.name)).toEqual(['Trip', 'Launch', 'Eid'])
  const now = new Date(2026, 10, 17, 15, 0).getTime()
  expect(countdowns.left(new Date(2026, 10, 20).getTime(), now)).toEqual(['days', 3])
  expect(countdowns.left(new Date(2026, 10, 18).getTime(), now)).toEqual(['tomorrow'])
  expect(countdowns.left(new Date(2026, 10, 17).getTime(), now)).toEqual(['today'])
  expect(countdowns.left(new Date(2026, 10, 17, 18, 0).getTime(), now)).toEqual(['hours', 3])
})

test('price alerts: only when the value goes past a limit you set', () => {
  expect(crossed('$99.50', '$101.20', '100', '')).toBe('above')
  expect(crossed('101', '102', '100', '')).toBeNull() // already above: told before
  expect(crossed('1,050', '980', '', '1000')).toBe('below')
  expect(crossed(undefined, '120', '100', '')).toBeNull() // the first reading is no news
  expect(crossed('99', '101', '', '')).toBeNull() // no limits
})

test('GitHub CI: checks done of all, failures, still running', () => {
  expect(ciState([{ status: 'completed', conclusion: 'success' }, { status: 'in_progress', conclusion: null }, { status: 'queued', conclusion: null }]))
    .toEqual({ total: 3, done: 1, failed: 0, running: true })
  expect(ciState([{ status: 'completed', conclusion: 'success' }, { status: 'completed', conclusion: 'failure' }]))
    .toEqual({ total: 2, done: 2, failed: 1, running: false })
  expect(ciState([])).toEqual({ total: 0, done: 0, failed: 0, running: false })
})

test('local servers: ports as people write them, each once, nothing odd', () => {
  expect(ports(['3000', ':5173', 'localhost:8080', 'http://127.0.0.1:4200/', '3000', 'abc', '70000', 0])).toEqual([3000, 5173, 8080, 4200])
  expect(ports(undefined as unknown as unknown[])).toEqual([])
})

test('GitHub buttons: merge only what is ready, run again only what failed', () => {
  const pr = { ci: { total: 3, done: 3, failed: 0, running: false }, mergeable: true, all: true, draft: false }
  const ids = (p: object) => buttonsFor({ ...pr, ...p }).map(b => b.id)
  expect(ids({})).toEqual(['merge'])
  expect(ids({ draft: true })).toEqual([])
  expect(ids({ mergeable: false })).toEqual([])
  expect(ids({ all: false })).toEqual([]) // more checks than one page
  expect(ids({ ci: { ...pr.ci, running: true, failed: 1 } })).toEqual([])
  expect(ids({ ci: { ...pr.ci, failed: 1 } })).toEqual(['rerun'])
})

test('GitHub: a merge names the commit the card showed, and a refusal says why', async () => {
  const sent: ToMain[] = [], calls: string[] = []
  let refuse = 409
  const api = 'https://api.github.com', pr = { number: 7, title: 'Fix', html_url: 'https://github.com/o/r/pull/7', repository_url: `${api}/repos/o/r`, head: { sha: 'abc' }, mergeable: true }
  const fetch = (async (u: URL, init: RequestInit) => {
    const p = u.pathname, m = init.method
    if (m !== 'GET') { calls.push(`${m} ${p} ${init.body}`); return new Response('{"message":"no"}', { status: refuse }) }
    return Response.json(p.endsWith('/check-runs') ? { total_count: 1, check_runs: [{ status: 'completed', conclusion: 'success' }] } : p === '/notifications' ? []
      : p === '/search/issues' ? (u.search.includes('author') ? { total_count: 1, items: [pr] } : { total_count: 0, items: [] }) : p === '/repos/o/r' ? { allow_merge_commit: false } : pr)
  }) as unknown as typeof globalThis.fetch
  const manifest = manifestSchema.parse(JSON.parse(fs.readFileSync('plugins/github/plugin.json', 'utf8')))
  const h = makeApi({ manifest, settings: {}, secrets: { token: 't' }, store: {}, send: m => sent.push(m), fetch, words: wordsOf('en', 'x.github.') })
  await startPlugin(fs.readFileSync('plugins/github/index.js', 'utf8'), 'github', h.api)
  const card = () => sent.findLast(m => m.type === 'widget' && m.widget.id === 'card')
  await expect.poll(() => card()).toMatchObject({ widget: { rows: [{ id: 'o/r#7', buttons: [{ id: 'merge', sure: true }] }] } })
  await h.action({ id: 'card', row: 'o/r#7', button: 'merge' })
  expect(calls).toEqual(['PUT /repos/o/r/pulls/7/merge {"sha":"abc","merge_method":"squash"}'])
  expect(sent.at(-1)).toMatchObject({ type: 'acted', row: 'o/r#7', error: expect.stringContaining('New commits') })
  refuse = 200
  await h.action({ id: 'card', row: 'o/r#7', button: 'merge' })
  expect(sent.at(-1)).toEqual({ type: 'acted', id: 'card', row: 'o/r#7', error: undefined })
  h.stop()
})

test('GitHub: one quick look at a time while CI runs, also without notifications; no merge past a failed status', async () => {
  vi.useFakeTimers()
  try {
    const sent: ToMain[] = [], api = 'https://api.github.com'
    let searches = 0, running = true
    const pr = { number: 7, title: 'Fix', html_url: 'https://github.com/o/r/pull/7', repository_url: `${api}/repos/o/r`, head: { sha: 'abc' }, mergeable: true, mergeable_state: 'unstable' }
    const fetch = (async (u: URL) => {
      const p = u.pathname
      if (p === '/notifications') return new Response('{}', { status: 403 }) // a fine-grained token
      if (p === '/search/issues' && u.search.includes('author')) { searches++; await new Promise(r => setTimeout(r, 2000)) }
      return Response.json(p.endsWith('/check-runs') ? { total_count: 1, check_runs: [{ status: running ? 'in_progress' : 'completed', conclusion: running ? null : 'success' }] }
        : p === '/search/issues' ? (u.search.includes('author') ? { total_count: 1, items: [pr] } : { total_count: 0, items: [] }) : pr)
    }) as unknown as typeof globalThis.fetch
    const manifest = manifestSchema.parse(JSON.parse(fs.readFileSync('plugins/github/plugin.json', 'utf8')))
    const h = makeApi({ manifest, settings: {}, secrets: { token: 't' }, store: {}, send: m => sent.push(m), fetch })
    await startPlugin(fs.readFileSync('plugins/github/index.js', 'utf8'), 'github', h.api)
    await vi.advanceTimersByTimeAsync(20 * 60_000)
    searches = 0
    await vi.advanceTimersByTimeAsync(10 * 60_000)
    expect(searches).toBeLessThanOrEqual(26) // every 30 s, and the regular look every 2 minutes
    running = false
    await vi.advanceTimersByTimeAsync(3 * 60_000)
    expect(sent.findLast(m => m.type === 'widget' && m.widget.id === 'card')).toMatchObject({ widget: { lines: [], rows: [{ id: 'o/r#7', buttons: [] }] } })
    h.stop()
  } finally { vi.useRealTimers() }
})

test('stopping a server: who listens on the port, and never a program that serves others', () => {
  const out = ['  TCP    0.0.0.0:3000   0.0.0.0:0   LISTENING   4120', '  TCP    [::1]:3000   [::]:0   ABH\u00d6REN   4120', '  TCP    127.0.0.1:3000   127.0.0.1:51000   ESTABLISHED   77',
    '  TCP    127.0.0.1:51000   127.0.0.1:3000   ESTABLISHED   78', '  TCP    0.0.0.0:13000   0.0.0.0:0   LISTENING   9'].join('\r\n')
  expect(listeners(out, 3000)).toEqual([4120])
  expect(listeners(out, 80)).toEqual([])
  expect(isShared(4, 'System')).toBe(true)
  expect(isShared(900, 'com.docker.backend.exe')).toBe(true)
  expect(isShared(900, '')).toBe(true) // unknown: leave it
  expect(isShared(900, 'node.exe')).toBe(false)
})
