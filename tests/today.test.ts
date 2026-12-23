import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { test, expect, vi } from 'vitest'
import { addCost, addTask, addUsage, costOf, dayLine, daysAt, emptyDay, forecast, limitNow, spentOf, usageAlerts, weekOf, type Days } from '../app/shared/today'
import { restLevel } from '../app/main/rest'
import { moodFor } from '../app/shared/pip'
import { validSettingsAction } from '../app/shared/settings-ui'
import { makeApi } from '../app/main/connectors/runner'
import { manifestSchema } from '../app/shared/connectors'
import { Store } from '../app/main/store'

const at = (d: string) => new Date(d).getTime()

test('usage alerts: once when passing 75%, 90% and 100%; the first report is only the baseline', () => {
  const w = (used: number) => ({ fiveHour: { used, resetsAt: 1 }, sevenDay: { used: 10, resetsAt: 2 } })
  expect(usageAlerts(undefined, w(90))).toEqual([])
  expect(usageAlerts(w(60), w(74))).toEqual([])
  expect(usageAlerts(w(74), w(76))).toEqual([{ window: 'fiveHour', level: 75, resetsAt: 1 }])
  expect(usageAlerts(w(76), w(85))).toEqual([])
  expect(usageAlerts(w(70), w(97))).toEqual([{ window: 'fiveHour', level: 90, resetsAt: 1 }]) // only the highest
  expect(usageAlerts(w(97), w(100))).toEqual([{ window: 'fiveHour', level: 100, resetsAt: 1 }])
  expect(usageAlerts(w(97), w(3))).toEqual([]) // a new window
})

test('the day: tasks add up, usage counts from the first report, a reset keeps what went before, a new day starts fresh', () => {
  let d: Days = { today: emptyDay(at('2026-11-07T09:00')), yesterday: null }
  d = addTask(d, at('2026-11-07T10:00'), { agent: 'claude', seconds: 600, files: 3 })
  d = addTask(d, at('2026-11-07T11:00'), { agent: 'codex', seconds: 60, files: 0 })
  expect([d.today.tasks, d.today.seconds, d.today.files, d.today.agents.claude?.tasks]).toEqual([2, 660, 3, 1])
  const week = (used: number) => ({ sevenDay: { used, resetsAt: 0 } })
  d = addUsage(d, at('2026-11-07T10:00'), 'claude', week(40))
  d = addUsage(d, at('2026-11-07T12:00'), 'claude', week(52))
  expect(spentOf(d.today.spent.claude!)).toBe(12)
  d = addUsage(d, at('2026-11-07T13:00'), 'claude', week(4)) // the week reset
  expect(spentOf(d.today.spent.claude!)).toBe(16)
  d = addUsage(d, at('2026-11-07T13:00'), 'dsh', { tokens: { session: 5, week: 1000 } })
  d = addUsage(d, at('2026-11-07T14:00'), 'dsh', { tokens: { session: 5, week: 1500 } })
  expect(d.today.spent.dsh).toMatchObject({ unit: 'tokens' })
  expect(spentOf(d.today.spent.dsh!)).toBe(500)
  const next = daysAt(d, at('2026-11-08T08:00'))
  expect(next.today.tasks).toBe(0)
  expect(next.yesterday?.tasks).toBe(2)
  expect(daysAt(d, at('2026-11-10T08:00')).yesterday).toBeNull() // older than yesterday: gone
})

test('rest: off while tucked, deep while away or in a game, light on battery, each as the settings allow', () => {
  const all = { away: true, games: true, battery: true }
  expect(restLevel({ away: false, game: false, battery: false }, all)).toBe('awake')
  expect(restLevel({ away: true, game: false, battery: true }, all)).toBe('deep')
  expect(restLevel({ away: false, game: true, battery: false }, all)).toBe('deep')
  expect(restLevel({ away: false, game: false, battery: true }, all)).toBe('light')
  expect(restLevel({ away: true, game: false, battery: false }, { ...all, away: false })).toBe('awake')
  expect(restLevel({ away: false, game: false, battery: false, tucked: true }, { away: false, games: false, battery: false })).toBe('off') // tucked: always
})

test('Pip looks worried for a moment when a limit is near', () => {
  const base = { status: 'ready' as const, now: 10_000, pokes: [], lovedAt: 0, happyAt: 0, sleepy: false, playing: false, hovering: false }
  expect(moodFor({ ...base, worriedAt: 8_000 })).toBe('alert')
  expect(moodFor({ ...base, worriedAt: 1_000 })).toBe('idle')
})

test('connectors rest: jobs wait while paused and run once on waking', async () => {
  vi.useFakeTimers()
  try {
    const h = makeApi({ manifest: manifestSchema.parse({ id: 't', name: 'T', permissions: {} }), settings: {}, secrets: {}, store: {}, send: () => {} })
    let runs = 0
    h.api.every('30s', () => { runs++ })
    await vi.advanceTimersByTimeAsync(0)
    expect(runs).toBe(1)
    h.pause(true)
    await vi.advanceTimersByTimeAsync(90_000)
    expect(runs).toBe(1)
    h.pause(false)
    await vi.advanceTimersByTimeAsync(0)
    expect(runs).toBe(2)
    h.stop()
  } finally { vi.useRealTimers() }
})

test('theme colours: only real colours and a sane radius pass; an edit saves and selects your own theme', () => {
  expect(validSettingsAction({ do: 'theme.edit', tokens: { accent: '#ff00aa', radius: 12 } })).toBe(true)
  expect(validSettingsAction({ do: 'theme.edit', tokens: { accent: 'red' } })).toBe(false)
  expect(validSettingsAction({ do: 'theme.edit', tokens: { font: '#ffffff' } })).toBe(false)
  expect(validSettingsAction({ do: 'theme.edit', tokens: { radius: 400 } })).toBe(false)
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'pebble-theme-'))
  const store = new Store(dir)
  store.editTheme({ accent: '#ff00aa' })
  expect(store.settings.theme).toBe('custom')
  expect(store.theme.tokens.accent).toBe('#ff00aa')
  expect(store.theme.tokens.background).toBeTruthy() // the rest comes from the theme in use
  store.editTheme({ radius: 8 })
  expect([store.theme.tokens.accent, store.theme.tokens.radius]).toEqual(['#ff00aa', 8])
})

test('the day line: things with a time today, 8 to 20 or longer when needed, and what comes next', () => {
  const now = at('2026-11-07T09:41')
  const todo = (text: string, due?: string, extra = {}) => ({ id: text, text, at: 0, done: false, due: due ? at(due) : undefined, ...extra })
  const none = { todos: [], focus: null, prayer: null, timers: [], events: [] }
  expect(dayLine({ now, ...none })).toEqual({ from: at('2026-11-07T08:00'), to: at('2026-11-07T20:00'), marks: [], next: null })
  const d = dayLine({ now, ...none,
    todos: [todo('call Sam', '2026-11-07T22:30'), todo('tomorrow', '2026-11-08T09:00'), todo('early', undefined, { done: true, doneAt: at('2026-11-07T06:20') })],
    focus: { seconds: 1500, endsAt: now + 600_000 }, events: [{ title: 'Design review', at: at('2026-11-07T10:05') }, { title: 'missed', at: at('2026-11-07T09:00') }] })
  expect(d.marks.map(m => m.text || m.kind)).toEqual(['early', 'missed', 'focus', 'Design review', 'call Sam'])
  expect([d.from, d.to, d.next?.text]).toEqual([at('2026-11-07T06:00'), at('2026-11-07T23:00'), 'Design review'])
  // the last hour of the day: the line ends at midnight, never later
  expect(dayLine({ now: at('2026-11-07T23:40'), ...none, prayer: { name: 'fajr', at: at('2026-11-08T05:00') } })).toMatchObject({ to: at('2026-11-08T00:00'), marks: [], next: null })
  expect(dayLine({ now, ...none, focus: { seconds: 1500, left: 900 } }).marks).toEqual([]) // paused: no end to show
})

test('usage today: a report a point lower, or an old one, is no new week', () => {
  const now = at('2026-11-07T10:00'), end = at('2026-11-10T00:00'), day = 86_400_000
  let d: Days = { today: emptyDay(now), yesterday: null }
  const spent = (used: number, resetsAt: number) => { d = addUsage(d, now, 'claude', { sevenDay: { used, resetsAt } }); return spentOf(d.today.spent.claude!) }
  expect([spent(40, end), spent(45, end), spent(44, end + 900), spent(20, end), spent(46, end)]).toEqual([0, 5, 5, 5, 6])
  expect([spent(3, end + 7 * day), spent(46, end), spent(5, end + 7 * day)]).toEqual([9, 9, 11]) // a real new week, then an old report
  const tokens = (week: number) => { d = addUsage(d, now, 'dsh', { tokens: { session: 1, week } }); return spentOf(d.today.spent.dsh!) }
  expect([tokens(1000), tokens(1500), tokens(900), tokens(1000)]).toEqual([0, 500, 500, 600]) // last week's tokens dropped out
})

test('forecast: the pace since the window started, and only when it says something', () => {
  const now = at('2026-11-07T12:00'), h = 3_600_000
  // 2.5 h into the 5-hour session, 80% used: full in 37.5 minutes, before the reset
  const f = forecast({ used: 80, resetsAt: now + 2.5 * h }, 'fiveHour', now)!
  expect(f.atReset).toBeCloseTo(160)
  expect(f.fullAt).toBeCloseTo(now + 0.625 * h, -3)
  expect(forecast({ used: 30, resetsAt: now + 2.5 * h }, 'fiveHour', now)).toEqual({ atReset: 60, fullAt: null })
  expect(forecast({ used: 20, resetsAt: now + 4.8 * h }, 'fiveHour', now)).toBeNull() // too early to say
  expect(forecast({ used: 100, resetsAt: now + h }, 'fiveHour', now)).toBeNull()
  expect(forecast({ used: 60, resetsAt: 0 }, 'sevenDay', now)).toBeNull() // no reset known
  expect(forecast({ used: 60, resetsAt: now + h }, 'spend', now)).toBeNull() // its length is not known
  expect(limitNow({ used: 97, resetsAt: now - 1 }, now).used).toBe(0) // it started over
  expect(limitNow({ used: 97, resetsAt: 0 }, now).used).toBe(97)
})

test('the week: seven days oldest first, older ones forgotten, yesterday from before weeks were kept', () => {
  const task = { agent: 'claude' as const, seconds: 60, files: 1 }
  let d: Days = { today: { ...emptyDay(at('2026-11-01T09:00')), tasks: 9 }, yesterday: null }
  for (const day of ['02', '04', '05']) d = addTask(d, at(`2026-11-${day}T09:00`), task)
  let w = weekOf(d, at('2026-11-07T09:00'))
  expect(w.map(x => x.day.tasks)).toEqual([9, 1, 0, 1, 1, 0, 0])
  w = weekOf(d, at('2026-11-09T09:00'))
  expect(w.map(x => x.day.tasks)).toEqual([0, 1, 1, 0, 0, 0, 0])
  const old: Days = { today: emptyDay(at('2026-11-07T09:00')), yesterday: { ...emptyDay(at('2026-11-06T09:00')), tasks: 3 } }
  expect(weekOf(old, at('2026-11-07T10:00')).at(-2)!.day.tasks).toBe(3)
  expect(weekOf(old, at('2026-11-08T10:00')).at(-3)!.day.tasks).toBe(3)
})

test('cost: what each report adds, a session that starts over, over midnight', () => {
  const t = at('2026-11-07T22:00')
  let d: Days = { today: emptyDay(t), yesterday: null }
  for (const [s, n] of [['a', 1], ['a', 1.5], ['a', 1.5], ['b', 2], ['a', 0.25]] as const) d = addCost(d, t, 'claude', s, n)
  expect(costOf(d.today)).toBeCloseTo(3.75)
  d = addCost(d, t + 3 * 3_600_000, 'claude', 'b', 3)
  expect(costOf(d.today)).toBeCloseTo(1)
  expect(costOf(d.past![0]!)).toBeCloseTo(3.75) // a day with a cost but no finished task is kept too
})
