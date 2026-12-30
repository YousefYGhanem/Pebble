// The extras next to the agents: music + lyrics, the file shelf, clipboard, notes, focus timer, PC stats, radios,
// phone drop. Main keeps them (app/main/extras); the island shows them and sends Actions back.

export interface Media {
  app: string
  title: string
  artist: string
  album: string
  playing: boolean
  positionMs: number
  durationMs: number
  /** when positionMs was measured (ms since 1970): the island moves the position on from there while playing */
  updatedAt: number
  canSeek: boolean
  canNext: boolean
  canPrevious: boolean
}

export interface LyricLine { t: number; text: string }

export interface ShelfFile {
  path: string
  name: string
  /** a data: URL: a thumbnail for images, else the file's icon */
  icon: string
  size: number
  addedAt: number
}

export interface ClipItem { id: number; text: string; at: number; pinned?: boolean; /** a copied picture: a small JPEG preview (the picture itself stays in main) */ image?: string; size?: string }
export interface Note { id: string; text: string; at: number }
/** A task: an optional time (a reminder on the island), done, and every day again if it repeats. */
export interface Todo { id: string; text: string; at: number; done: boolean; doneAt?: number; due?: number; daily?: boolean }

export interface FocusTimer {
  /** total length, s */
  seconds: number
  /** running: when it ends (ms since 1970) */
  endsAt?: number
  /** paused: what was left, s */
  left?: number
  /** a break between rounds (not counted, and the focus guard rests) */
  break?: boolean
}

/** The last focus timer that ran out (not stopped): what to offer next, and the rounds done today. */
export interface FocusDone { at: number; wasBreak: boolean; /** the length of the last round, s */ round: number; today: number; day: string }

export interface Drop {
  /** the address the phone opens (in the QR code) */
  url: string
  /** a QR code of url, as an SVG data: URL */
  qr: string
  /** the phone opened the page */
  connected: boolean
  /** why a phone may not get through: the network is set to Public, or the firewall has no rule for Pebble */
  blocked?: 'public' | 'firewall'
  /** files received from the phone this time */
  received: number
  expiresAt: number
}

export interface ExtrasState {
  media: Media | null
  /** the album art of media, as a data: URL */
  art: string | null
  /** timed lyrics of the song (null: none found or lyrics off) */
  lyrics: LyricLine[] | null
  shelf: ShelfFile[]
  clipboard: ClipItem[]
  notes: Note[]
  focus: FocusTimer | null
  focusDone: FocusDone | null
  todos: Todo[]
  /** each app's own volume (the Music page's Apps), read when asked */
  mixer: { name: string; volume: number; muted: boolean }[] | null
  /** the quick bar: today's currency rates (units per 1 EUR), fetched when a currency question is typed */
  rates: Record<string, number> | null
  /** the quick bar's last answer from Pip's chat provider: a translation (key "<to>|<text>") or ask/explain/summarize */
  translated: { key: string; text?: string; error?: string } | null
  /** the text on the clipboard when the quick bar opened (its clipboard tools work on it); memory only */
  clipText: string
  /** timers you started in the quick bar ("timer 10m pasta"), soonest first; memory only */
  timers: { id: string; name: string; endsAt: number }[]
  /** the colour the picker read under the mouse */
  picked: { hex: string; at: number } | null
  /** the next prayer (Settings → Reminders → Prayer times) */
  prayer: { name: string; at: number } | null
  /** today's screen time: the apps you spent most time in (Settings → Extras → Screen time) */
  screen: { name: string; seconds: number }[]
  /** glasses of water today (the water reminder's Done) */
  glasses: number
  /** Windows' power mode (null: not available) */
  power: 'efficiency' | 'balanced' | 'performance' | null
  /** the game strip shows (a full-screen game, Settings → Island → Game strip) */
  strip: boolean
  /** the default microphone is muted (null: there is none) */
  mic: boolean | null
  /** 0–100 */
  system: { cpu: number; ram: number; gpu?: number | null; gpuTemp?: number | null; cpuTemp?: number | null }
  radios: { wifi?: boolean; bluetooth?: boolean } | null
  drop: Drop | null
  /** the speakers' volume (0–100), as Windows has it: the Music page's slider follows it */
  volume: { level: number; muted: boolean } | null
  /** wireless accessories' batteries (Bluetooth, game controllers, Razer receivers), read every few minutes */
  accessories: Accessory[]
}

export interface Accessory { name: string; kind: 'mouse' | 'keyboard' | 'headset' | 'controller' | 'device'; level: number; charging?: boolean }
export const BATTERY_LOW = 20
export const BATTERY_CRITICAL = 10
/** The low-battery alerts a new reading brings: each accessory once at 20% and once at 10%, and again only after it
 *  charged (or passed 30%). `told` keeps what was said, by name. */
export function batteryAlerts(list: Accessory[], told: Map<string, number>): { a: Accessory; critical: boolean }[] {
  const out: { a: Accessory; critical: boolean }[] = []
  for (const a of list) {
    if (a.charging || a.level > BATTERY_LOW + 10) { told.delete(a.name); continue }
    const stage = a.level <= BATTERY_CRITICAL ? 2 : a.level <= BATTERY_LOW ? 1 : 0
    if (stage > (told.get(a.name) ?? 0)) { told.set(a.name, stage); out.push({ a, critical: stage === 2 }) }
  }
  return out
}

/** nothing yet (a fresh start; a copy for each user) */
export const emptyExtras = (): ExtrasState => ({ media: null, art: null, lyrics: null, shelf: [], clipboard: [], notes: [], focus: null, focusDone: null, todos: [], mixer: null, rates: null, translated: null, clipText: '', timers: [], picked: null, prayer: null, screen: [], glasses: 0, power: null, strip: false, mic: null, system: { cpu: 0, ram: 0 }, radios: null, drop: null, volume: null, accessories: [] })

/** Everything the island can ask main to do with the extras (validated in main). */
export type Action =
  | { do: 'media'; action: 'toggle' | 'pause' | 'next' | 'previous' | 'seek'; positionMs?: number }
  | { do: 'volume'; volume?: number; muted?: boolean }
  | { do: 'shelf.add'; paths: string[] }
  | { do: 'shelf.open' | 'shelf.reveal' | 'shelf.remove' | 'shelf.drag'; path: string }
  | { do: 'shelf.clear' }
  | { do: 'snip' }
  | { do: 'clip.copy'; id: number }
  | { do: 'clip.clear' }
  | { do: 'clip.remove'; id: number }
  | { do: 'clip.pin'; id: number }
  | { do: 'update.install' }
  | { do: 'focus.sound'; sound: 'off' | 'rain' | 'deep' | 'waves' }
  | { do: 'mic.toggle' }
  | { do: 'mixer.refresh' }
  | { do: 'quick.rates' }
  | { do: 'quick.clip' }
  | { do: 'quick.pick' }
  | { do: 'quick.copy'; text: string }
  | { do: 'quick.translate'; text: string; to: string }
  | { do: 'timer.start'; seconds: number; name: string }
  | { do: 'timer.stop'; id: string }
  | { do: 'mixer.set'; name: string; volume?: number; muted?: boolean }
  | { do: 'wellness'; what: 'water' | 'stand'; done: boolean }
  | { do: 'power'; mode: 'efficiency' | 'balanced' | 'performance' }
  | { do: 'todo.add'; text: string; due?: number; daily?: boolean }
  | { do: 'todo.toggle' | 'todo.done' | 'todo.remove'; id: string }
  | { do: 'todo.snooze'; id: string; minutes: number }
  | { do: 'tip.seen'; id: 'ask' | 'tuck' | 'drop' }
  | { do: 'notes.save'; notes: Note[] }
  | { do: 'focus.start'; seconds: number; break?: boolean }
  | { do: 'focus.pause' | 'focus.resume' | 'focus.stop' }
  | { do: 'radio'; kind: 'wifi' | 'bluetooth'; on: boolean }
  | { do: 'open'; what: 'wifi' | 'bluetooth' }
  | { do: 'drop.start' | 'drop.stop' | 'drop.allow' | 'drop.network' }
  | { do: 'settings.open'; tab?: 'connectors' }
  | { do: 'chat.send'; text: string }
  | { do: 'chat.signIn' }
  | { do: 'chat.stop' | 'chat.clear' | 'chat.windows' | 'chat.dictate' }
  | { do: 'chat.look'; hwnd: number }
  | { do: 'chat.undo'; id: string }
  | { do: 'chat.answer'; id: string; yes: boolean }
  | { do: 'chat.say'; at: number | null }
  | { do: 'word.check' | 'word.close' }
  | { do: 'word.apply'; picks: number[] }
  | { do: 'widget.open'; plugin: string; id: string; /** a row's own link */ row?: string }
  | { do: 'widget.act'; plugin: string; id: string; row: string; button: string }
  | { do: 'awake'; on: boolean }

/** The lyric line sung at positionMs (index into lines), or -1 before the first. */
export function lyricIndex(lines: LyricLine[], positionMs: number): number {
  let lo = 0, hi = lines.length - 1, found = -1
  while (lo <= hi) {
    const mid = (lo + hi) >> 1
    if (lines[mid]!.t <= positionMs) { found = mid; lo = mid + 1 } else hi = mid - 1
  }
  return found
}

/** Where the song is now: the last measured position, moved on by the time since (while playing). */
export function positionNow(m: Media, now: number): number {
  return Math.min(m.durationMs || Infinity, m.positionMs + (m.playing ? Math.max(0, now - m.updatedAt) : 0))
}

/** Seconds left on the focus timer (0 when done). */
export function focusLeft(f: FocusTimer, now: number): number {
  if (f.left !== undefined) return f.left
  return Math.max(0, Math.round(((f.endsAt ?? now) - now) / 1000))
}

/**
 * Copied text that looks like a key, token or password (one word, long, of mixed letters and digits, or a known
 * prefix): the clipboard page shows only its ends.
 */
export function looksSecret(text: string): boolean {
  const s = text.trim()
  if (s.length < 16 || /\s/.test(s)) return false
  if (/^(sk-|sk_|pk_|rk_|ghp_|gho_|ghs_|github_pat_|glpat-|xox[abpr]-|AKIA|AIza|eyJ)/.test(s)) return true
  return s.length >= 24 && /[a-z]/.test(s) && /[A-Z]/.test(s) && /\d/.test(s) && !/[\\:.]/.test(s) // not a path, an address or a file name
}

/** "sk-a…3f9c": the ends of a secret, the rest hidden */
export const maskSecret = (s: string) => `${s.trim().slice(0, 4)}••••••${s.trim().slice(-4)}`

/** A focus timer ran out: a round counts toward today (a break does not), and its length is offered again. */
export function focusFinished(prev: FocusDone | null, f: FocusTimer, now: number): FocusDone {
  const d = new Date(now), day = `${d.getFullYear()}-${d.getMonth() + 1}-${d.getDate()}`
  const before = prev?.day === day ? prev.today : 0
  return { at: now, wasBreak: !!f.break, round: f.break ? (prev?.round ?? 25 * 60) : f.seconds, today: before + (f.break ? 0 : 1), day }
}

export const MAX_NOTES = 50, MAX_NOTE_TEXT = 20_000, MAX_TODOS = 100

/** A new task on top. A full list gives up its oldest finished task; one of open tasks only takes no more (null). */
export function addTodo(list: Todo[], t: Todo, max: number): Todo[] | null {
  if (list.length < max) return [t, ...list]
  const i = list.findLastIndex(x => x.done)
  return i < 0 ? null : [t, ...list.slice(0, i), ...list.slice(i + 1)]
}

/** The clipboard list: pinned ones first and always kept, then the newest others up to max. */
export function trimClips(list: ClipItem[], max: number): ClipItem[] {
  return [...list.filter(c => c.pinned), ...list.filter(c => !c.pinned).slice(0, max)]
}

/** The Windows drive is almost full: under 8% or 5 GB free. */
export const diskLow = (free: number, total: number) => total > 0 && (free / total < 0.08 || free < 5e9)

/** A short notice the island shows for a moment (a "peek"): something on the PC just changed. */
export type Notice =
  | { kind: 'device'; name: string }
  | { kind: 'caps'; on: boolean }
  | { kind: 'keyboard'; lang: string }
  | { kind: 'mute'; on: boolean }
  | { kind: 'mic'; on: boolean }
  | { kind: 'todo'; id: string; text: string }
  | { kind: 'timer'; text: string }
  | { kind: 'disk'; drive: string; free: number }
  | { kind: 'battery'; name: string; device: Accessory['kind']; level: number; critical: boolean }
  | { kind: 'connected'; name: string; device: Accessory['kind']; level?: number; charging?: boolean }
  | { kind: 'wellness'; what: 'water' | 'stand' }
  | { kind: 'prayer'; name: string }
  | { kind: 'usage'; agent: string; window: 'fiveHour' | 'sevenDay' | 'spend'; level: number; when: string; /** at this pace, full at… */ full?: string }
  | { kind: 'usageReset'; agent: string; window: 'fiveHour' | 'sevenDay' | 'spend' }

export interface PcState { muted: boolean; device: string; mic: boolean | null; caps: boolean; keyboard: string }

/** What changed between two readings of the PC, as notices (the first reading is only the baseline). */
export function noticesFor(prev: PcState | null, now: PcState): Notice[] {
  if (!prev) return []
  const out: Notice[] = []
  if (now.device && prev.device && now.device !== prev.device) out.push({ kind: 'device', name: now.device })
  if (now.caps !== prev.caps) out.push({ kind: 'caps', on: now.caps })
  if (now.keyboard && prev.keyboard && now.keyboard !== prev.keyboard) out.push({ kind: 'keyboard', lang: now.keyboard })
  if (now.muted !== prev.muted) out.push({ kind: 'mute', on: now.muted })
  if (now.mic !== null && prev.mic !== null && now.mic !== prev.mic) out.push({ kind: 'mic', on: now.mic })
  return out
}

// ---------- tasks ----------

const dayOf = (t: number) => new Date(t).toDateString()

/** Ticked or unticked; a daily task ticked moves on to its next day (and is open again). */
export function toggleTodo(t: Todo, now: number): Todo {
  if (t.done) return { ...t, done: false, doneAt: undefined }
  if (t.daily && t.due) {
    let due = t.due
    while (due <= now) { const d = new Date(due); d.setDate(d.getDate() + 1); due = d.getTime() } // same clock time across DST
    return { ...t, done: false, doneAt: now, due }
  }
  return { ...t, done: true, doneAt: now }
}

/** The next reminder to give: the earliest open task with a time (null: none). */
export const nextDue = (list: Todo[]) => list.filter(t => !t.done && t.due).sort((a, b) => a.due! - b.due!)[0] ?? null

/** Today's tasks: the ones due today or ticked today, and how many are done ("4/5 done today"). */
export function todayProgress(list: Todo[], now: number): { done: number; total: number } {
  const today = dayOf(now)
  const mine = list.filter(t => (t.due && dayOf(t.due) === today) || (t.doneAt && dayOf(t.doneAt) === today) || (!t.due && !t.done))
  return { done: mine.filter(t => t.doneAt && dayOf(t.doneAt) === today).length, total: mine.length }
}
