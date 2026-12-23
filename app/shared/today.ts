import type { Agent } from './state'
import type { Usage } from './ipc'
import type { FocusTimer, Todo } from './extras'

// Two things about your agents' day, pure so they are testable: the usage limits they just went past (alerts), and
// what they did today (the summary card on the island's Home page).

// ---------- usage alerts ----------

export type UsageWindow = 'fiveHour' | 'sevenDay' | 'spend'
// reached (100), close (90), near (75): a warning while there is still room to plan; highest first
const ALERT_LEVELS = [100, 90, 75] as const

/** The limits a CLI just went past (only the highest, if a jump passed both). A new window starts below them again. */
export function usageAlerts(prev: Usage | undefined, next: Usage): { window: UsageWindow; level: number; resetsAt: number }[] {
  const out: { window: UsageWindow; level: number; resetsAt: number }[] = []
  for (const w of ['fiveHour', 'sevenDay', 'spend'] as const) {
    const a = prev?.[w], b = next[w]
    if (!a || !b) continue // the first report after a start is the baseline, not news
    const level = ALERT_LEVELS.find(l => a.used < l && b.used >= l)
    if (level) out.push({ window: w, level, resetsAt: b.resetsAt })
  }
  return out
}

type Limit = { used: number; resetsAt: number }

/** A limit as of now: once its reset has passed it is empty again, whatever the last report said. */
export const limitNow = <T extends Limit>(l: T, now: number): T => (l.resetsAt && l.resetsAt <= now ? { ...l, used: 0, resetsAt: 0 } : l)

export const usageNow = (u: Usage, now: number): Usage => ({ ...u, fiveHour: u.fiveHour && limitNow(u.fiveHour, now), sevenDay: u.sevenDay && limitNow(u.sevenDay, now), spend: u.spend && limitNow(u.spend, now), extra: u.extra?.map(e => limitNow(e, now)) })

const WINDOW_MS = { fiveHour: 5 * 3_600_000, sevenDay: 7 * 86_400_000 }

/**
 * Where a limit is heading at the pace since its window started: when it is full (only if that is before the reset), and
 * how much is used by the reset. null: too early to say (the first tenth of a window), hardly used, or already full.
 */
export function forecast(l: Limit | undefined, window: UsageWindow, now: number): { fullAt: number | null; atReset: number } | null {
  if (!l || window === 'spend' || l.resetsAt <= now || l.used < 5 || l.used >= 100) return null
  const length = WINDOW_MS[window], gone = length - (l.resetsAt - now)
  if (gone < length / 10) return null
  const atReset = (l.used / gone) * length
  return { atReset, fullAt: atReset > 100 ? now + ((100 - l.used) / l.used) * gone : null }
}

// ---------- the day ----------

/** How much of a CLI's usage went today: % of the week (plans) or tokens (pay as you go). */
export interface Spent { unit: '%' | 'tokens'; base: number; prev: number; acc: number; /** %: when that week starts over, as last reported */ at?: number }

export interface Day {
  /** local date, YYYY-MM-DD */
  day: string
  tasks: number
  seconds: number
  files: number
  /** cost: US dollars, as the CLI estimates it (Claude Code: at list prices) */
  agents: Partial<Record<Agent, { tasks: number; seconds: number; cost?: number }>>
  spent: Partial<Record<Agent, Spent>>
}

export interface Days {
  today: Day
  yesterday: Day | null
  /** the days before today that had something, newest first (six at most: with today, a week) */
  past?: Day[]
  /** each session's cost so far, to know what a new report adds (the last 50) */
  costs?: Record<string, number>
}

const dayKey = (t: number) => { const d = new Date(t); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}` }
export const emptyDay = (t: number): Day => ({ day: dayKey(t), tasks: 0, seconds: 0, files: 0, agents: {}, spent: {} })

/** noon, n days before now (noon: no daylight-saving change moves it to another day) */
const daysBack = (now: number, n: number) => { const d = new Date(now); d.setHours(12, 0, 0, 0); d.setDate(d.getDate() - n); return d.getTime() }
export const costOf = (d: Day) => Object.values(d.agents).reduce((n, a) => n + (a?.cost ?? 0), 0)

/** The last seven days, oldest first; a day without tasks is there too, empty. */
export function weekOf(d: Days, now: number): { at: number; day: Day }[] {
  const v = daysAt(d, now), known = [v.today, ...(v.past ?? (v.yesterday ? [v.yesterday] : []))]
  return Array.from({ length: 7 }, (_, i) => { const at = daysBack(now, 6 - i); return { at, day: known.find(x => x.day === dayKey(at)) ?? emptyDay(at) } })
}

/** Today and yesterday as of `now` (a new day moves today to yesterday; an older one is forgotten). */
export function daysAt(d: Days, now: number): Days {
  const key = dayKey(now)
  if (d.today.day === key) return d
  const yesterday = dayKey(new Date(now).setHours(0, 0, 0, 0) - 1)
  const first = dayKey(daysBack(now, 6))
  const past = [d.today, ...(d.past ?? (d.yesterday ? [d.yesterday] : []))].filter(x => x.day >= first && (x.tasks || costOf(x)))
  return { ...d, today: emptyDay(now), yesterday: d.today.day === yesterday && d.today.tasks ? d.today : null, past }
}

/** A finished task. */
export function addTask(d: Days, now: number, t: { agent: Agent; seconds: number; files: number }): Days {
  const v = daysAt(d, now), { today } = v
  const a = today.agents[t.agent] ?? { tasks: 0, seconds: 0 }
  return { ...v, today: { ...today, tasks: today.tasks + 1, seconds: today.seconds + t.seconds, files: today.files + t.files,
    agents: { ...today.agents, [t.agent]: { ...a, tasks: a.tasks + 1, seconds: a.seconds + t.seconds } } } }
}

/** A session's cost so far, in dollars: what it adds since its last report goes to today. A lower total started over. */
export function addCost(d: Days, now: number, agent: Agent, session: string, total: number): Days {
  const v = daysAt(d, now), before = v.costs?.[session] ?? 0
  const more = total < before ? total : total - before
  if (!(more > 0)) return v
  const a = v.today.agents[agent] ?? { tasks: 0, seconds: 0 }
  const { [session]: _, ...others } = v.costs ?? {}
  return { ...v, costs: Object.fromEntries([...Object.entries(others), [session, total]].slice(-50)),
    today: { ...v.today, agents: { ...v.today.agents, [agent]: { ...a, cost: (a.cost ?? 0) + more } } } }
}

/**
 * A usage report: the first one of the day is the starting point; a week that starts over mid-day keeps what went before.
 * A lower % alone is no new week: the status line and Anthropic differ by a point, and an idle session tells an old one.
 */
export function addUsage(d: Days, now: number, agent: Agent, u: Usage): Days {
  const unit = u.sevenDay ? '%' : u.tokens ? 'tokens' : null
  if (!unit) return d
  const v = unit === '%' ? u.sevenDay!.used : u.tokens!.week
  const v0 = daysAt(d, now), { today } = v0
  const s = today.spent[agent], at = u.sevenDay?.resetsAt || undefined
  const later = s?.at && at ? at - s.at : null // how much later this report's week ends (null: not known)
  if (s?.unit === unit && later !== null && later < -3_600_000) return v0 // still about last week
  const next: Spent = !s || s.unit !== unit ? { unit, base: v, prev: v, acc: 0, at }
    : v >= s.prev ? { ...s, prev: v, at: at ?? s.at }
    : unit === 'tokens' ? { ...s, base: s.base - (s.prev - v), prev: v } // the last 7 days: old ones dropped out
    : (later === null ? v < s.prev / 2 : later > 3_600_000) ? { unit, base: 0, prev: v, acc: s.acc + s.prev - s.base, at }
    : s
  return { ...v0, today: { ...today, spent: { ...today.spent, [agent]: next } } }
}

export const spentOf = (s: Spent) => Math.max(0, s.acc + s.prev - s.base)

// ---------- the day line (Home) ----------

export interface DayMark { kind: 'event' | 'task' | 'timer' | 'prayer' | 'focus'; at: number; /** focus: when the round ends */ end?: number; text: string; done?: boolean }
export interface DayLine { from: number; to: number; marks: DayMark[]; /** the next thing with a time */ next: DayMark | null }

/** Everything with a time today, on one line: 8:00 to 20:00, longer when now or a mark is outside it. */
export function dayLine(o: { now: number; todos: Todo[]; focus: FocusTimer | null; prayer: { name: string; at: number } | null; timers: { name: string; endsAt: number }[]; events: { title: string; at: number }[] }): DayLine {
  const hour = (h: number) => new Date(o.now).setHours(h, 0, 0, 0)
  const start = hour(0), end = hour(24)
  const marks: DayMark[] = [
    ...o.events.map(e => ({ kind: 'event' as const, at: e.at, text: e.title })),
    ...o.todos.filter(t => t.due && !t.done).map(t => ({ kind: 'task' as const, at: t.due!, text: t.text })),
    ...o.todos.filter(t => t.doneAt).map(t => ({ kind: 'task' as const, at: t.doneAt!, text: t.text, done: true })),
    ...o.timers.map(t => ({ kind: 'timer' as const, at: t.endsAt, text: t.name })),
    ...(o.prayer ? [{ kind: 'prayer' as const, at: o.prayer.at, text: o.prayer.name }] : []),
    ...(o.focus?.endsAt ? [{ kind: 'focus' as const, at: o.focus.endsAt - o.focus.seconds * 1000, end: o.focus.endsAt, text: '' }] : [])
  ].filter(m => m.at >= start && m.at < end).sort((a, b) => a.at - b.at)
  const times = [o.now, ...marks.flatMap(m => [m.at, m.end ?? m.at])]
  const first = new Date(Math.min(...times)).getHours(), last = Math.max(...times)
  let to = hour(20)
  for (let h = 21; last > to && h <= 24; h++) to = hour(h)
  return { from: hour(Math.min(8, first)), to, marks, next: marks.find(m => m.kind !== 'focus' && !m.done && m.at > o.now) ?? null }
}
