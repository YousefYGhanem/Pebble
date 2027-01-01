<script lang="ts">
  import { untrack } from 'svelte'
  import type { Answer, IslandState } from '../../shared/ipc'
  import { AGENT_NAMES, recommended, risky, type Session, type Status } from '../../shared/state'
  import type { Scene } from '../../shared/island'
  import { applyTheme } from '../theme'
  import { locale, setLanguage, t } from '../i18n.svelte'
  import { WORDS } from '../../shared/i18n'
  import AgentsPage from './AgentsPage.svelte'
  import HomePage from './HomePage.svelte'
  import MusicPage from './MusicPage.svelte'
  import FilesPage from './FilesPage.svelte'
  import ClipboardPage from './ClipboardPage.svelte'
  import NotesPage from './NotesPage.svelte'
  import FocusPage from './FocusPage.svelte'
  import WidgetsPage from './WidgetsPage.svelte'
  import ChatPage from './ChatPage.svelte'
  import PageNav from './PageNav.svelte'
  import Wave from './Wave.svelte'
  import { fly } from 'svelte/transition'
  import { emitPeak } from './peak'
  import { PAGES, albumColor, clock, detailText, hhmm, type Page } from './pages'
  import { BATTERY_LOW, focusLeft, lyricIndex, positionNow, type Action, type ExtrasState } from '../../shared/extras'
  import type { Widget } from '../../shared/connectors'
  import type { ChatState } from '../../shared/chat'
  import { chirp, type Chirp } from './sound'
  import { playNoise } from './noise'
  import { RectSpring, Spring, contentOpacity, jelly, type Rect } from './spring'
  import { modeFor, rank, sizeFor, type Mode } from './layout'
  import { BUMP_ROOM, drawIsland, drawSplitPill, islandLength, islandPath, type Box } from './draw'
  import { dayStart, drawSkin, skinFor } from './skins'
  import { Light, drawLap, drawLight, lapWait, rgbOf } from './light'
  import Words from './Words.svelte'
  import Icon from './Icon.svelte'
  import StatusMark from './StatusMark.svelte'
  import { undo } from './undo.svelte'
  import { drawPip, HATS } from './pip'
  import { EYES, PEARL_RADIUS, drawSeat, seatGap, type Tint } from './pearl'
  import { isLight, pipColors, restingEyes } from '../../shared/pip'
  import { confetti, hearts, particlesAlive, stepParticles } from './particles'
  import { MOODS, moodFor, outfitFor, type Mood } from '../../shared/pip'
  import { sceneSetup, type SceneSetup } from './scenes'

  // ---------- state (Svelte) ----------
  let view = $state<IslandState | null>(null)
  let scene = $state<Scene | null>(null)
  let sceneSessions = $state<Session[]>([])
  let split = $state(false)
  let open = $state(false)
  let tucked = $state(false)
  // gone: after goodbye the island stays closed (quitting, or until the test scene says hello again)
  let phase = $state<'hello' | 'normal' | 'bye' | 'gone'>('hello')
  let now = $state(Date.now())
  let contentHeight = $state(0)
  let systemReduced = $state(matchMedia('(prefers-reduced-motion: reduce)').matches)
  let canvas = $state<HTMLCanvasElement>(), lapCanvas = $state<HTMLCanvasElement>()
  let clip = $state<HTMLDivElement>()
  let content = $state<HTMLDivElement>()
  let selected = $state<string>() // the session shown on the Agents page
  let page = $state<Page>('home')
  const started = dayStart() // living skins: how long today has been
  let hover = $state(false) // the mouse is on the island
  let stage = $state<{ x: number; y: number } | null>(null) // Pip thinks: the place his chat page keeps for him
  let dropping = $state(false) // a file is being dragged over the island
  let album = $state<string | null>(null) // the album's colour, "r, g, b"
  let sceneExtras = $state<Partial<ExtrasState>>({})
  let sceneWidgets = $state<Widget[] | null>(null)
  let sceneChat = $state<ChatState | null>(null)
  let sceneUsage = $state<SceneSetup['usage']>()
  let sceneDays = $state<SceneSetup['days']>()
  let sceneTab = $state<SceneSetup['tab']>()

  const sessions = $derived(scene ? sceneSessions : (view?.sessions ?? []))
  // when each session finished or stopped (an error, a usage limit), as the island first saw it: it goes quiet after a
  // while even if nobody opens it (its "last activity" time moves with every hook event, so it cannot tell)
  const stoppedSince = new Map<string, { turn: string; at: number }>()
  const withStops = $derived.by(() => {
    for (const id of stoppedSince.keys()) if (!sessions.some(s => s.id === id)) stoppedSince.delete(id) // ended sessions
    return sessions.map(s => {
      if (s.status !== 'error' && s.status !== 'done') { stoppedSince.delete(s.id); return s }
      const turn = `${s.status} ${s.agent === 'cli' ? s.at : s.startedAt}` // each `pebble notify` is one of its own
      if (stoppedSince.get(s.id)?.turn !== turn) stoppedSince.set(s.id, { turn, at: Date.now() })
      return { ...s, stoppedAt: stoppedSince.get(s.id)!.at }
    })
  })
  const shown = $derived(view ? rank(withStops, view.settings.features.doneSeconds, now, open) : [])
  const top = $derived<Session | undefined>(shown[0])
  const extras = $derived<ExtrasState | undefined>(view ? { ...view.extras, ...(scene ? sceneExtras : {}) } : undefined)
  const music = $derived(!!view?.settings.music.enabled && !!extras?.media?.playing)
  // ---------- peeks: a short line for a moment when something on the PC changes ----------
  // a peek: an icon in a ring (ring: how full, 0–1), a title over a short line, and a value on the right
  interface Peek { icon: string; title: string; sub?: string; value?: string; ring?: number; tone?: 'ok' | 'warn' | 'info' }
  let notice = $state<(Peek & { n: number }) | null>(null)
  // a task that is due: stays until you tick it or snooze it (or ten minutes pass)
  let reminder = $state<{ id: string; text: string; wellness?: 'water' | 'stand' } | null>(null)
  let reminderTimer: ReturnType<typeof setTimeout> | undefined
  function remindDone(how: 'done' | 'snooze') {
    if (!reminder) return
    if (reminder.wellness) act({ do: 'wellness', what: reminder.wellness, done: how === 'done' })
    else act(how === 'done' ? { do: 'todo.done', id: reminder.id } : { do: 'todo.snooze', id: reminder.id, minutes: 10 })
    reminder = null
  }
  let noticeN = 0
  const DEVICE_ICON = { mouse: 'mouse', keyboard: 'keyboard', headset: 'headset', controller: 'gamepad', device: 'battery' } as const
  function peek(p: Peek) {
    if (scene || !view?.settings.features.peeks) return
    const n = ++noticeN
    notice = { ...p, n }
    setTimeout(() => { if (notice?.n === n) notice = null }, 3000)
  }
  // a language code in your language's words ("ar-SA" → "Arabic")
  const languageName = (code: string) => { try { return new Intl.DisplayNames([locale()], { type: 'language' }).of(code.split('-')[0]!) ?? code } catch { return code } }
  const focusOn = $derived(!!extras?.focus)
  const busy = $derived(shown.find(x => x.status !== 'ready'))
  const widgets = $derived<Widget[]>(sceneWidgets ?? view?.widgets ?? [])
  /** a connector's live thing (a match, a call, an upload): it takes the small island while it lasts */
  const activity = $derived(widgets.find(w => w.kind === 'activity'))
  const chipText = (c: string) => widgets.find(w => `widget:${w.plugin}/${w.id}` === c)?.text ?? ''
  const mode = $derived<Mode>(phase === 'normal' ? modeFor({ tucked, open, sessions: shown, extra: music || focusOn || dropping || !!activity || !!notice || !!reminder || !!extras?.strip || !!extras?.timers.length }) : 'resting')
  /** what the medium island shows: a drop > music > an agent > a connector's live activity > the focus timer */
  // the game strip grows with what it shows (a reading this PC does not give is left out)
  const stripCount = $derived(view && extras ? view.settings.strip.items.filter(i => i === 'cpuTemp' ? extras!.system.cpuTemp != null : i === 'gpu' ? extras!.system.gpu != null
    : i === 'gpuTemp' ? extras!.system.gpuTemp != null : i === 'agent' ? !!top && top.status !== 'ready' : i === 'music' ? !!extras!.media?.playing : true).length + (view.settings.strip.items.some(i => i === 'agent' || i === 'music') ? 1.5 : 0) : 3)
  const medium = $derived<'strip' | 'drop' | 'reminder' | 'notice' | 'music' | 'agent' | 'activity' | 'focus' | 'timer'>(extras?.strip ? 'strip' : dropping ? 'drop' : reminder ? 'reminder' : notice ? 'notice' : extras?.timers.length && !busy ? 'timer' : music && !(busy && busy.status === 'error') ? 'music' : busy ? 'agent' : activity ? 'activity' : focusOn ? 'focus' : 'agent')
  const chips = $derived(view ? [view.settings.island.chips.left, view.settings.island.chips.right] : ['none', 'none'])
  const chipCount = $derived(chips.filter(c => c !== 'none').length)
  const lyricAt = $derived(extras?.lyrics && extras.media ? lyricIndex(extras.lyrics, positionNow(extras.media, now) + 250) : -1)
  const lyric = $derived(extras?.lyrics && extras.media ? extras.lyrics[lyricAt]?.text ?? '' : '')
  let battery = $state<{ level: number; charging: boolean } | null>(null)
  const reduced = $derived(view ? (view.settings.motion.mode === 'system' ? systemReduced : view.settings.motion.mode === 'reduced') : false)
  /** resting, the mouse on it: a peek at the time and the weather (chips, if you chose any, already say something) */
  const peeking = $derived(phase === 'normal' && mode === 'resting' && hover && !chipCount)
  const sky = $derived(widgets.find(w => w.plugin === 'weather' && w.kind === 'chip')?.text)
  /** the small island is about an agent: Pip stands in front, on the left */
  const agentLine = $derived(mode === 'medium' && medium === 'agent' && !!top)
  /** a task just finished: a bigger line for a moment */
  const bigDone = $derived(agentLine && top!.status === 'done' && now - top!.at < 6000 && view?.settings.island.compact === 'detailed')
  /** the ask card has room for a big Pip */
  const bigAsk = $derived(mode === 'ask' && (view?.settings.island.askWidth ?? 0) >= 380)
  const chatBusy = $derived(mode === 'open' && page === 'chat' && !!(sceneChat ?? view?.chat)?.busy)
  const rtl = $derived(WORDS[locale()]?.['language.dir'] === 'rtl')

  /** Pip is the glass pearl, who sits in a seat of the island (else the robot) */
  const pearl = $derived(view?.settings.pip.style === 'pearl')

  /** Pip's light: its colour, how strong (0–100), and where it comes from when that is not Pip (from the centre) */
  const lit = $derived.by((): { color: string; power: number; x?: number } => {
    if (!view) return { color: '#fff', power: 0 }
    const tok = view.theme.tokens, status = top?.status ?? 'ready'
    const song = album ? `rgb(${album})` : tok.accent
    if (mode === 'ask') return { color: tok.question, power: 85 }
    if (mode === 'open') {
      if (page === 'music' && extras?.media) return { color: song, power: 40, x: (rtl ? 1 : -1) * (target.w / 2 - 100) }
      if (page === 'agents' && status !== 'ready') return { color: tok[status], power: 45 }
      if (page === 'chat') return { color: tok.accent, power: chatBusy ? 100 : 40 }
      return { color: tok.accent, power: 30 }
    }
    if (mode === 'medium') {
      if (medium === 'strip' || medium === 'drop') return { color: tok.text, power: 0 }
      if (medium === 'music') return { color: song, power: 60, x: -(target.w / 2 - 26) }
      if (medium === 'notice') return { color: notice?.tone === 'warn' ? tok.question : notice?.tone === 'ok' ? tok.done : tok.running, power: 40 }
      if (medium === 'reminder') return { color: tok.question, power: 45 }
      if (medium === 'agent' && status !== 'ready') return { color: tok[status], power: status === 'running' ? 55 : 75 }
      return { color: tok.accent, power: 35 }
    }
    if (pearl) return { color: tok.accent, power: mode === 'tucked' ? 0 : peeking ? 24 : 16 }
    return { color: tok.text, power: mode === 'tucked' ? 0 : peeking ? 18 : 10 }
  })
  /** someone works on what you see: a light runs round the edge */
  const lapping = $derived((agentLine && top!.status === 'running') || chatBusy)

  const target = $derived.by(() => {
    if (!view) return { w: 0, h: 0, r: 0 }
    const t0 = sizeFor(mode, view.settings.island, contentHeight)
    const t = peeking ? { w: Math.max(t0.w, 264), h: Math.max(t0.h, 42), r: Math.max(t0.h, 42) / 2 }
      : bigDone ? { w: Math.max(t0.w, 380), h: Math.max(t0.h, 56), r: 28 }
      : mode === 'medium' && medium === 'notice' && notice ? { w: Math.max(t0.w, 340), h: Math.max(t0.h, 52), r: 26 }
      : mode === 'medium' && medium === 'strip' ? { w: Math.min(640, 50 + 66 * stripCount), h: 24, r: 12 }
      : mode === 'medium' && view.settings.island.compact === 'minimal' ? { ...t0, w: Math.min(t0.w, 200) } : t0
    const room = chips.reduce((n, c) => n + (c === 'none' ? 0 : c.startsWith('widget:') ? 110 : 52), 0)
    return mode === 'resting' && room ? { ...t, w: t.w + room } : t // room for the chips left and right of Pip
  })
  const asking = $derived(shown.find(x => x.ask))
  /** a question small enough to answer right in the compact card: one question, up to three options, one choice */
  const quick = $derived(asking?.ask?.kind === 'question' && asking.ask.questions.length === 1 && !asking.ask.questions[0]!.multiSelect && asking.ask.questions[0]!.options.length <= 3 ? asking.ask.questions[0] : undefined)

  // ---------- motion (plain objects, stepped every frame; Svelte never sees these) ----------
  const DOT: Rect = { w: 14, h: 0, r: 7 }
  const rect = new RectSpring(DOT)
  const top0 = new Spring(0) // the island's top: floating sits a little below the edge, tucked hugs it
  const splitW = new Spring(0)
  const eyes = new Spring(0) // 0 closed … 100 open
  const eyeDx = new Spring(0) // eyes relative to the island's centre / top
  const eyeY = new Spring(16)
  const pipS = new Spring(20) // Pip's size
  const light = new Light()
  // the pearl: his colour flows into the next one in step with the light, his eyes into the next mood's (x100)
  const fade = new Spring(100), eye = EYES.idle.map(v => new Spring(v * 100))
  let tint: Tint = { color: '#7556fa', calm: true }, was: Tint | undefined
  let kickAt = -1, running = false, last = 0, byeThen: (() => void) | null = null

  // ---------- Pip ----------
  const lookX = new Spring(0), lookY = new Spring(0) // eyes follow the mouse (×100)
  let pokes: number[] = [], lovedAt = 0, happyAt = 0, worriedAt = 0, pokedAt = 0, blinkAt = -1e9, wink = false
  let pipAt = { x: 0, y: 0, r: 0 } // where Pip is drawn now (for poking)
  const images = new Map<string, HTMLImageElement>() // your own outfits
  /** test mode can show any mood */
  const forced = $derived<Mood | null>(MOODS.find(m => scene === `pip-${m}`) ?? null)
  const outfit = $derived(view ? outfitFor(view.settings.pip.outfit, view.pip.done, new Date(now), view.pip.custom.map(c => c.id)) : null)
  const say = (c: Chirp) => { if (view?.settings.features.sound) chirp(c) }
  /** a short mood ends by itself: draw once more when it does */
  const later = (ms: number) => setTimeout(wake, ms)

  function scheduleBlink() {
    // tucked away, Pip is not drawn: no blinks to draw either
    setTimeout(() => { if (mode !== 'tucked') { blinkAt = performance.now(); wink = Math.random() < 1 / 6; wake() } scheduleBlink() }, 2000 + Math.random() * 4000)
  }
  scheduleBlink()

  // particles are motion too: none with reduced motion
  function love(x = pipAt.x, y = pipAt.y + pipAt.r) { lovedAt = Date.now(); if (!reduced) hearts(x, y); say('love'); wake(); later(2600) }
  const celebrate = () => { if (!reduced) confetti(innerWidth / 2, top0.value + rect.value.h) }
  /** Pip is glad for a moment (a task or a focus round done, you came back) */
  function cheer(c: Chirp) { happyAt = Date.now(); kick(); say(c); later(3100) }

  function poke() {
    const t = Date.now()
    pokes = [...pokes.filter(p => t - p < 3000), t]
    pokedAt = t
    say(pokes.length >= 6 ? 'dizzy' : pokes.length >= 3 ? 'grumpy' : 'poke')
    kick()
    later(3100)
  }

  // ---------- targets follow the state ----------
  $effect(() => {
    if (!view) return
    const s = view.settings.island
    if (phase === 'hello' || phase === 'normal') rect.setTarget(target)
    top0.target = s.style === 'floating' && mode !== 'tucked' ? s.offsetTop : 0
    splitW.target = (split || (medium === 'music' && !!busy)) && phase === 'normal' && (mode === 'medium' || mode === 'resting') ? 36 : 0
    // open: in the top right corner (every page header keeps that room free: .pip-room)
    // an agent's line and question: in front, on the left; thinking: in the middle of his page
    // the pearl sits nearer the island's edge, which swells round him
    eyeDx.target = agentLine ? -(target.w / 2 - 28) : mode === 'medium' ? target.w / 2 - 26 : bigAsk ? -(target.w / 2 - (pearl ? 46 : 62)) : mode === 'ask' ? target.w / 2 - 30
      : mode === 'open' ? (stage ? stage.x : target.w / 2 - (pearl ? 32 : 44)) : 0
    eyeY.target = mode === 'open' ? (stage ? stage.y : 28) : mode === 'ask' && !bigAsk ? 20 : target.h / 2
    pipS.target = bigAsk ? 54 : mode === 'open' ? (stage ? 40 : 28) : bigDone ? 32 : Math.min(26, Math.max(10, target.h * 0.62))
    if (reduced) for (const sp of [top0, splitW, eyeDx, eyeY, pipS]) { sp.value = sp.target; sp.velocity = 0 }
    if (reduced && phase === 'normal') rect.snap(target)
    void lit, lapping, view.theme, view.settings.pip, album // a colour change needs a frame too
    wake()
  })

  // ---------- events from main ----------
  let lastStatus: Record<string, Status> = {}
  // read out by screen readers (WCAG 4.1.3): what finished or stopped (polite), what needs you (an alert)
  let said = $state(''), alerted = $state('')

  function noticeChanges(list: Session[]) {
    for (const x of list) {
      const before = lastStatus[x.id]
      if (x.status === 'done' && before && before !== 'done') {
        said = t('i.sr.done', { project: x.project })
        cheer('done')
        if (x.startedAt && Date.now() - x.startedAt > 120_000) celebrate() // a long task
      }
      if (x.ask && before !== 'question') { alerted = t('i.sr.asks', { project: x.project, text: x.ask.kind === 'permission' ? x.ask.summary : detailText(x.detail) }); kick(); say('question') }
      if (x.status === 'error' && before && before !== 'error') said = t('i.sr.stopped', { project: x.project })
    }
    lastStatus = Object.fromEntries(list.map(x => [x.id, x.status]))
  }

  window.pebble.onChat(c => { if (view) view = { ...view, chat: c } })
  window.pebble.onState(s => {
    applyTheme(s.theme)
    setLanguage(s.settings.general.language, false)
    const first = !view
    if (view && s.pip.achievements.length > view.pip.achievements.length) { celebrate(); say('achievement'); love() }
    for (const c of s.pip.custom) if (!images.has(c.id)) { const img = new Image(); img.onload = () => wake(); img.src = c.data; images.set(c.id, img) }
    view = s
    if (!scene) noticeChanges(s.sessions)
    if (first) startHello()
    // a focus timer ran out (not stopped by hand): Pip is happy and chimes
    if (prevFocus?.endsAt && !s.extras.focus && prevFocus.endsAt - Date.now() < 2000) cheer('done')
    prevFocus = s.extras.focus
    // you are back after Pip fell asleep: he wakes up glad to see you
    if (prevSleepy && !s.pip.sleepy && !scene) cheer('hello')
    prevSleepy = s.pip.sleepy
    // an update is ready: one peek (the Home page keeps the button)
    if (s.update && s.update !== lastUpdate) peek({ icon: 'download', title: t('i.peek.updateTitle', { version: s.update }), sub: t('i.peek.updateSub'), tone: 'ok' })
    lastUpdate = s.update
    if (s.extras.art !== lastArt) { lastArt = s.extras.art; album = null; if (lastArt) albumColor(lastArt).then(c => (album = c)) }
  })
  let prevFocus: ExtrasState['focus'] = null, lastArt: string | null = null, prevSleepy = false, lastUpdate: string | null = null
  // while frames run (Pip dances to the music) the wave moves with them: two clocks would paint the window twice as often
  let level: number | null = null
  window.pebble.onPeak(p => { if (running) level = p; else emitPeak(p) })
  ;(navigator as Navigator & { getBattery?: () => Promise<{ level: number; charging: boolean; addEventListener(e: string, f: () => void): void }> }).getBattery?.().then(b => {
    const read = () => (battery = { level: Math.round(b.level * 100), charging: b.charging })
    read(); b.addEventListener('levelchange', read)
    // plugged in: a peek with the battery's level
    b.addEventListener('chargingchange', () => {
      read()
      if (b.charging) peek({ icon: 'battery', title: t('i.peek.chargingTitle'), sub: t('i.peek.chargingSub'), value: `${Math.round(b.level * 100)}%`, ring: b.level, tone: 'ok' })
    })
  }).catch(() => {})

  // the focus sound plays while a round runs (not on a break, not paused)
  $effect(() => {
    const f = extras?.focus
    playNoise(!scene && f && !f.break && f.left === undefined ? (view?.settings.music.focusSound ?? 'off') : 'off')
  })
  // opened or closed: the welcome tour ticks it off while you try
  $effect(() => { const on = mode === 'open'; if (!scene) window.pebble.opened(on) })
  // tucked away: every service rests (main), until the island comes back
  $effect(() => { const on = mode === 'tucked'; if (!scene) window.pebble.tucked(on) })

  // opening the island: the Agents page when an agent has something to show; the page of what the island's line shows
  // (the song, the focus timer, a live activity); else Home. Shortcuts and links open their own page (onPage).
  $effect(() => {
    if (!open) return
    // decided once, when it opens (later session updates must not pull you away from the page you went to)
    page = untrack(() => shown.some(x => x.ask || x.status === 'running' || (x.status === 'done' && !x.seenAt) || x.status === 'error')) ? 'agents'
      : untrack(() => ({ music: 'music', focus: 'focus', activity: 'widgets' } as Partial<Record<string, Page>>)[medium] ?? 'home')
  })
  // the new page slides in from the side it sits on in the page row
  let pagePrev: Page = 'home'
  const pageDir = $derived.by(() => {
    const i = PAGES.findIndex(p => p.id === page), j = PAGES.findIndex(p => p.id === pagePrev)
    pagePrev = page
    return i >= j ? 1 : -1
  })
  const act = (a: Action) => { if (!scene) window.pebble.act(a) }
  window.pebble.onExpand(id => { tucked = false; open = true; if (id) { selected = id; queueMicrotask(() => (page = 'agents')) } })
  // a shortcut opened a page (voice: start listening in the chat's message box)
  let listen = $state(false)
  window.pebble.onPage((p, l) => { tucked = false; open = true; queueMicrotask(() => (page = p as Page)); if (l) listen = true })
  let voice: HTMLAudioElement | undefined
  window.pebble.onWorry(() => { worriedAt = Date.now(); kick(); say('question'); later(4100) })
  window.pebble.onPlay(url => { voice?.pause(); voice = url ? new Audio(url) : undefined; void voice?.play() })
  window.pebble.onToggle(() => {
    if (tucked) { tucked = false; open = true } else open = !open
    if (open) focusFirst(); else window.pebble.release()
  })
  // the toggle shortcut gave the island the keyboard (main): start on the question if there is one, else the page row
  function focusFirst() {
    setTimeout(() => (clip?.querySelector<HTMLElement>('.ask button, .buttons button, [role=tab][tabindex="0"]'))?.focus(), 80)
  }
  // Esc closes the island and gives the keyboard back to the app you were in (a question stays unanswered)
  addEventListener('keydown', e => {
    if (e.key !== 'Escape') return
    open = false
    window.pebble.release()
  })
  window.pebble.onTuck(() => { tucked = !tucked; open = false })
  window.pebble.onNotice(n => {
    if (n.kind === 'todo' || n.kind === 'wellness') {
      reminder = n.kind === 'todo' ? { id: n.id, text: n.text } : { id: n.what, text: t(`i.well.${n.what}`), wellness: n.what }
      kick(); say('question')
      clearTimeout(reminderTimer)
      reminderTimer = setTimeout(() => (reminder = null), 10 * 60_000)
      return
    }
    // a device name "Headphones (AirPods Pro)": the part in brackets is the device itself
    if (n.kind === 'connected') peek({ icon: DEVICE_ICON[n.device], title: n.name, sub: t(`i.peek.connected.${n.device}`) + (n.charging ? ` · ${t('i.peek.chargingTitle')}` : ''),
      value: n.level ? `${n.level}%` : undefined, ring: n.level ? n.level / 100 : undefined, tone: n.level !== undefined && n.level <= BATTERY_LOW && !n.charging ? 'warn' : 'ok' })
    else if (n.kind === 'battery') peek({ icon: DEVICE_ICON[n.device], title: n.name, sub: t(n.critical ? 'i.peek.batteryCritical' : 'i.peek.batteryLow'), value: `${n.level}%`, ring: n.level / 100, tone: 'warn' })
    else if (n.kind === 'disk') peek({ icon: 'files', title: t('i.peek.diskTitle'), sub: t('i.peek.diskSub', { drive: n.drive, gb: (n.free / 1e9).toFixed(1) }), tone: 'warn' })
    else if (n.kind === 'timer') { peek({ icon: 'focus', title: t('i.timer.done'), sub: n.text || t('i.timer.name'), tone: 'ok' }); say('done') }
    else if (n.kind === 'prayer') { peek({ icon: 'moon', title: t(`prayer.${n.name}`), sub: t('i.prayer.now'), tone: 'ok' }); say('done') }
    else if (n.kind === 'usage') peek({ icon: 'agents', title: t(n.level >= 100 ? 'i.peek.usageReached' : 'i.peek.usageTitle', { agent: n.agent, n: n.level }),
      sub: `${t(`i.usage.${n.window}`)}${n.when ? ` · ${t('i.usage.resets', { when: n.when })}` : ''}${n.full ? ` · ${t('i.usage.full', { when: n.full })}` : ''}`, value: `${n.level}%`, ring: n.level / 100, tone: 'warn' })
    else if (n.kind === 'usageReset') { peek({ icon: 'agents', title: t('i.peek.usageFresh', { agent: n.agent }), sub: t(`i.usage.${n.window}`), value: '0%', ring: 0, tone: 'ok' }); cheer('done') }
    else if (n.kind === 'device') peek({ icon: 'speaker', title: /\(([^)]+)\)/.exec(n.name)?.[1] ?? n.name, sub: t('i.peek.deviceSub') })
    else if (n.kind === 'caps') peek({ icon: 'keyboard', title: 'Caps Lock', value: t(n.on ? 'i.peek.on' : 'i.peek.off'), tone: n.on ? 'warn' : 'info' })
    else if (n.kind === 'keyboard') peek({ icon: 'keyboard', title: t('i.peek.keyboardTitle'), value: languageName(n.lang) })
    else if (n.kind === 'mute') peek({ icon: 'speaker', title: t('i.peek.soundTitle'), value: t(n.on ? 'i.peek.mutedValue' : 'i.peek.on'), tone: n.on ? 'warn' : 'info' })
    else if (n.kind === 'mic') peek({ icon: n.on ? 'micoff' : 'mic', title: t('i.peek.micTitle'), sub: t('i.peek.micSub'), value: t(n.on ? 'i.peek.mutedValue' : 'i.peek.on'), tone: n.on ? 'warn' : 'info' })
  })
  // the network dropped, or came back
  addEventListener('offline', () => peek({ icon: 'wifi', title: t('i.peek.offlineTitle'), sub: t('i.peek.offlineSub'), tone: 'warn' }))
  addEventListener('online', () => peek({ icon: 'wifi', title: t('i.peek.onlineTitle'), tone: 'ok' }))
  window.pebble.onPeek(on => { tucked = on; open = false })
  window.pebble.onBye(() => startBye(() => window.pebble.byeDone()))
  window.pebble.onScene(s => {
    scene = s
    const setup = s ? sceneSetup(s) : { sessions: [] }
    sceneSessions = setup.sessions
    sceneExtras = setup.extras ?? {}
    sceneWidgets = setup.widgets ?? null
    sceneChat = setup.chat ?? null
    sceneUsage = setup.usage
    sceneDays = setup.days
    sceneTab = setup.tab
    dropping = !!setup.dropping
    open = !!setup.open; tucked = !!setup.tucked; hover = !!setup.hover; split = !!setup.split
    if (setup.page) { const p = setup.page; queueMicrotask(() => (page = p)) }
    lastStatus = {}
    if (phase === 'gone' && s !== 'bye') phase = 'normal' // another scene after the goodbye scene
    if (s === 'hello') startHello()
    if (s === 'bye') startBye(() => setTimeout(startHello, 600))
    if (s === 'jelly' || s === 'done' || s === 'ask') kick()
    if (s === 'done') say('done')
    if (s === 'pip-happy') { happyAt = Date.now(); celebrate(); say('done') }
    if (s === 'pip-love') love()
    if (s === 'pip-dizzy' || s === 'pip-grumpy') kick()
    wake()
  })
  window.pebble.ready()
  matchMedia('(prefers-reduced-motion: reduce)').addEventListener('change', e => (systemReduced = e.matches))
  addEventListener('resize', wake) // another screen or scale
  setInterval(() => { if (mode === 'tucked' && !shown.some(x => x.status === 'error' || x.status === 'done')) return; now = Date.now(); if (extras?.focus?.endsAt) wake() }, 1000) // the focus ring moves on each second

  // ---------- hello, goodbye, jelly ----------
  // Hello: a dot comes out of the top edge, springs open into the resting pill, the eyes grow from a line, a wobble.
  function startHello() {
    phase = 'hello'
    rect.snap(DOT)
    eyes.value = eyes.target = 0
    say('hello')
    wake()
    setTimeout(kick, reduced ? 0 : 480)
    setTimeout(() => (phase = 'normal'), reduced ? 0 : 1100)
  }

  // Goodbye: the eyes close, then the island shrinks back into the edge; then (quitting) Pebble ends.
  function startBye(then: () => void) {
    if (reduced) { phase = 'gone'; rect.snap(DOT); wake(); then(); return }
    phase = 'bye'
    say('bye')
    byeThen = then
    open = false
    wake()
  }

  function kick() { if (!reduced) { kickAt = performance.now(); wake() } }

  // ---------- the frame loop: runs only while something moves (0 fps when the island rests) ----------
  // at most ~60 fps: a 144/240 Hz screen would otherwise draw (and the GPU compose) every motion 2-4 times as often
  const next = () => setTimeout(() => requestAnimationFrame(frame), 12)
  function wake() {
    if (running) return
    running = true
    last = 0
    requestAnimationFrame(frame)
  }

  function frame(t: number) {
    if (!view || !canvas) { running = false; return }
    const dt = last ? Math.min(1 / 20, (t - last) / 1000) : 1 / 60
    last = t
    const speed = view.settings.motion.speed

    eyes.target = phase === 'bye' || phase === 'gone' ? 0 : phase === 'hello' ? (rect.progress() > 0.85 ? 100 : 0) : 100
    if (phase === 'bye') {
      if (eyes.value < 5) rect.setTarget(DOT)
      if (rect.h.target === 0 && rect.h.value < 0.6) { const then = byeThen; byeThen = null; phase = 'gone'; rect.snap(DOT); then?.() }
    }
    rect.step(dt, speed)
    for (const [sp, response] of [[top0, 0.38], [splitW, 0.38], [eyes, 0.2], [eyeDx, 0.38], [eyeY, 0.38], [pipS, 0.4], [lookX, 0.25], [lookY, 0.25]] as const) sp.step(dt, response / speed, 1)
    light.step(dt, speed)
    fade.step(dt, 0.5 / speed, 1)
    for (const sp of eye) sp.step(dt, 0.3 / speed, 0.7)
    if (kickAt >= 0 && t - kickAt > 1200) kickAt = -1

    let mood: Mood = 'idle'
    try { mood = draw(t, dt) } catch (err) { console.error('island frame:', err) } // one bad frame must never stop the island
    if (level !== null) { emitPeak(level); level = null }

    const moving = !rect.settled || !light.settled || !fade.settled || !eye.every(sp => sp.settled) || [top0, splitW, eyes, eyeDx, eyeY, pipS, lookX, lookY].some(sp => !sp.settled)
    const blinking = t - blinkAt < 160
    // what moves by itself: some moods and the split pill's running line (held still with reduced motion), particles
    const lively = !reduced && (mood === 'dizzy' || mood === 'dancing' || (splitW.value > 0.5 && top?.status !== 'done'))
    if (moving || blinking || particlesAlive() || kickAt >= 0 || phase === 'hello' || phase === 'bye') next()
    // only the dance or the running line moves: 20 fps is enough for them, for hours of music or a long agent run
    else if (lively) setTimeout(() => requestAnimationFrame(frame), 50)
    else running = false
  }

  // the light that runs round the edge while someone works: smooth, on a canvas of its own as big as the island, so the
  // rest of the island is not drawn again for it
  let lapBox: Box | null = null
  $effect(() => {
    const c = lapCanvas
    if (!c) return
    let id = 0, timer: ReturnType<typeof setTimeout>, from = 0
    const EAR = 10 // the notch's curves reach past its sides
    const step = (t: number) => {
      const period = chatBusy ? 3000 : 3600, notch = view?.settings.island.style === 'notch'
      timer = setTimeout(() => (id = requestAnimationFrame(step)), lapBox ? lapWait(islandLength(lapBox, notch), period) : 22)
      if (!lapBox || !view) return
      from ||= t
      const b = lapBox, dpr = devicePixelRatio, W = Math.ceil((b.w + 2 * EAR) * dpr), room = b.bump ? BUMP_ROOM : 0, H = Math.ceil((b.h + 2 * room) * dpr)
      if (c.width !== W || c.height !== H) { c.width = W; c.height = H; c.style.width = `${W / dpr}px`; c.style.height = `${H / dpr}px` }
      c.style.transform = `translate(${b.x - EAR}px, ${b.y - room}px)`
      const ctx = c.getContext('2d')!
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
      ctx.clearRect(0, 0, W, H)
      const fade = Math.min(1, (t - from) / 400)
      drawLap(ctx, { ...b, x: EAR, y: room, bump: b.bump && { ...b.bump, x: b.bump.x - b.x + EAR, y: b.bump.y - b.y + room } }, light, notch, (t / period) % 1, fade * (view.theme.tokens.light ?? 1))
    }
    id = requestAnimationFrame(step)
    return () => { clearTimeout(timer); cancelAnimationFrame(id) }
  })

  /** Where Pip is and how big: size as pip.ts means it, r his own radius, seat how far the island swells round him. */
  function pipPlace(b: Box, k: number) {
    const hat = !!outfit && (HATS.has(outfit) || images.has(outfit)), hung = view!.settings.island.style === 'notch'
    /** with the island's squash, and always inside it, also while it still shrinks or grows */
    const xFor = (r: number) => { const far = Math.max(0, b.w / 2 - r - 3); return innerWidth / 2 + Math.max(-far, Math.min(far, eyeDx.value * (b.w / Math.max(1, rect.value.w)))) }
    if (!pearl) {
      // a hat needs room in the small island: Pip gets a little smaller and sits a little lower
      const size = Math.min(pipS.value, b.h * 0.8) * (hat && b.h < 60 ? 0.8 : 1)
      const mid = Math.min(eyeY.value, Math.max(b.h / 2, b.h - size * 0.8))
      return { x: xFor(size * 0.65), y: b.y + (!hat ? mid : b.h < 60 ? mid + size * 0.22 : Math.max(mid, size * 1.22)), size, r: size * 0.65, seat: size * 0.75 }
    }
    const size = Math.min(pipS.value, b.h * 0.8) * (hat && b.h < 60 ? 0.9 : 1) * (0.35 + 0.65 * eyes.value / 100), r = size * PEARL_RADIUS
    const mid = Math.min(eyeY.value, Math.max(b.h / 2, b.h - size * 0.8))
    // a hat may stick out above a floating island, never above the screen: there he sits lower, and his seat with him
    const y = b.y + (hat ? Math.max(mid, r * 1.62 - Math.min(b.y, 7)) : mid)
    // on the move the seat sinks back in, and it swells again where he stops
    const sunk = Math.min(5, Math.abs(eyeDx.velocity) * 0.008)
    return { x: xFor(r), y, size, r, seat: Math.max(1, (r + seatGap(r) - sunk) * (1 + k)) }
  }

  function recolor(to: Tint) {
    if (to.color === tint.color && !!to.calm === !!tint.calm && !!to.dim === !!tint.dim) return
    was = tint
    tint = to
    fade.value = 0; fade.velocity = 0
    fade.target = 100
  }

  function draw(t: number, dt: number): Mood {
    const ctx = canvas!.getContext('2d')!
    // a small island at rest needs only the top of the window (its shadow counted): every frame uploads the whole canvas
    const small = mode !== 'open' && mode !== 'ask' && rect.settled && top0.settled && kickAt < 0 && phase === 'normal' && !particlesAlive()
    const W = innerWidth, H = small ? Math.min(innerHeight, Math.ceil((top0.value + rect.value.h + 24) / 64) * 64) : innerHeight, dpr = devicePixelRatio
    if (canvas!.width !== Math.round(W * dpr) || canvas!.height !== Math.round(H * dpr)) {
      canvas!.width = Math.round(W * dpr)
      canvas!.height = Math.round(H * dpr)
      canvas!.style.height = `${H}px`
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
    ctx.clearRect(0, 0, W, H)

    const s = view!.settings, tok = view!.theme.tokens
    const at = reduced ? 0 : t // the clock of things that move by themselves (still with reduced motion)
    const v = rect.value
    const k = kickAt >= 0 ? jelly((t - kickAt) / 1000) : 0 // squash and stretch
    const w = v.w * (1 + k), h = Math.max(0, v.h * (1 - k * 0.6))
    const box: Box = { x: W / 2 - w / 2, y: top0.value, w, h, r: v.r }
    const status: Status = top?.status ?? 'ready'
    const colorOf = (st: Status) => ({ ready: tok.ready, running: tok.running, done: tok.done, error: tok.error, question: tok.question })[st]
    const line = status === 'ready' ? tok.muted : colorOf(status)
    const thin = h < 8 && mode === 'tucked'
    const mood = forced ?? moodFor({ status, now: Date.now(), pokes, lovedAt, happyAt, worriedAt, sleepy: view!.pip.sleepy, playing: view!.pip.playing, hovering })
    const openness = eyes.value / 100, pipShows = openness > 0.02 && h > 14 && mode !== 'tucked'
    const at0 = pipShows ? pipPlace(box, k) : null
    if (at0 && pearl) box.bump = { x: at0.x, y: at0.y, r: at0.seat, k: at0.r * (at0.r < 22 ? 0.95 : 0.5) }

    drawIsland(ctx, box, {
      notch: s.island.style === 'notch',
      fill: thin ? line : tok.background,
      alpha: thin ? 1 : 1 - s.island.seeThrough / 100,
      shadow: s.island.style === 'floating' && !thin,
      // the album's colour while music plays, else a neutral light
      edge: thin ? undefined : music && album ? album : '255, 255, 255'
    })
    light.aim(rgbOf(ctx, lit.color), lit.power, lit.x ?? eyeDx.target)
    if (reduced) light.snap()
    drawLight(ctx, box, light, { notch: s.island.style === 'notch', y: eyeY.value, strength: tok.light ?? 1 })
    lapBox = box
    // tucked, the line's pattern says the state without its colour: dashed = stopped, dotted = needs you
    if (thin && (status === 'error' || status === 'question')) {
      const step = status === 'error' ? 14 : 7, gap = status === 'error' ? 5 : 3
      ctx.save()
      ctx.globalCompositeOperation = 'destination-out'
      for (let x = box.x + step; x < box.x + box.w - step; x += step) ctx.fillRect(x, box.y - 1, gap, box.h + 2)
      ctx.restore()
    }

    if (s.island.skins && !thin && mode === 'resting') {
      const d = new Date()
      drawSkin(ctx, box, s.island.style === 'notch', skinFor({ cpu: view!.extras.system.cpu, hour: d.getHours(), dayHours: (d.getTime() - started) / 3.6e6 }), at)
    }

    // a file dragged over the island: it glows warm from the bottom, ready to catch it (animation #13)
    if (dropping && h > 8) {
      ctx.save()
      islandPath(ctx, box, s.island.style === 'notch')
      ctx.clip()
      const g = ctx.createLinearGradient(0, box.y + h, 0, box.y)
      g.addColorStop(0, 'rgba(255, 209, 102, 0.55)')
      g.addColorStop(1, 'rgba(255, 209, 102, 0)')
      ctx.fillStyle = g
      ctx.fillRect(box.x - BUMP_ROOM, box.y - BUMP_ROOM, w + 2 * BUMP_ROOM, h + 2 * BUMP_ROOM)
      ctx.restore()
    }

    if (splitW.value > 0.5) {
      const sh = Math.min(h, s.island.height)
      drawSplitPill(ctx, { x: box.x - 8 - splitW.value, y: box.y, w: splitW.value, h: sh, r: sh / 2 },
        { fill: tok.background, alpha: 1 - s.island.seeThrough / 100, color: status === 'done' ? tok.done : tok.running, t: at / 1600, done: status === 'done' })
    }

    if (at0) {
      const { x, y, size } = at0
      const bt = (t - blinkAt) / 140
      const blink = bt >= 0 && bt < 1 && (mood === 'idle' || mood === 'curious' || mood === 'focused')
      const look = pipColors(s.pip, tok), onLight = isLight(tok.background)
      if (pearl) {
        // his colour: what the agent does, else the song's or the theme's, paler
        const song = medium === 'music' && album ? `rgb(${album})` : tok.accent
        recolor(status === 'ready' ? { color: song, calm: true, dim: mood === 'sleepy' } : { color: colorOf(status) })
        EYES[mood].forEach((v, i) => (eye[i]!.target = v * 100))
        if (reduced) for (const sp of [fade, ...eye]) { sp.value = sp.target; sp.velocity = 0 }
        drawSeat(ctx, x, y, at0.r, onLight)
      }
      // he stretches a little the way he goes
      const rush = pearl ? Math.min(0.1, Math.abs(eyeDx.velocity) * 1.2e-4) : 0
      drawPip(ctx, {
        x, y, size, mood, t: at / 1000, squash: k * 1.6 + rush,
        pearl: pearl ? { tint, was, fade: Math.max(0, Math.min(1, fade.value / 100)), eye: eye.map(sp => sp.value / 100), onLight } : undefined,
        color: status === 'ready' ? restingEyes(tok.text, look.visor) : colorOf(status), ...look,
        open: openness * (blink && !wink ? Math.abs(1 - 2 * bt) : 1), wink: blink && wink,
        lookX: lookX.value / 100, lookY: lookY.value / 100,
        outfit, outfitImage: outfit ? images.get(outfit) : undefined
      })
      pipAt = { x, y, r: at0.seat }
      // a focus timer runs: a ring round Pip that empties as the time passes (animation #18)
      const f = extras?.focus
      if (f && mode !== 'open') {
        const left = focusLeft(f, Date.now()) / f.seconds
        ctx.save()
        ctx.lineWidth = 2.2
        ctx.lineCap = 'round'
        ctx.strokeStyle = tok.text
        ctx.globalAlpha = 0.18
        // the pearl's ring is the rim of his seat
        const ring = pearl ? at0.r + 3 : size * 0.86
        ctx.beginPath(); ctx.arc(x, y, ring, 0, Math.PI * 2); ctx.stroke()
        ctx.globalAlpha = 1
        ctx.strokeStyle = tok.accent
        ctx.beginPath(); ctx.arc(x, y, ring, -Math.PI / 2, -Math.PI / 2 + Math.PI * 2 * left); ctx.stroke()
        ctx.restore()
      }
    }
    stepParticles(ctx, dt)

    // the page content rides along inside the island's current outline
    if (clip && content) {
      const r = Math.min(v.r, h / 2)
      clip.style.transform = `translate(${box.x}px, ${box.y}px)`
      clip.style.width = `${w}px`
      clip.style.height = `${h}px`
      clip.style.borderRadius = s.island.style === 'notch' ? `0 0 ${r}px ${r}px` : `${r}px`
      content.style.transform = `translateX(${(w - rect.target.w) / 2}px)`
      content.style.opacity = phase === 'normal' ? String(contentOpacity(rect.progress(), mode === 'open' ? 0.7 : 0.9)) : '0'
    }
    return mood
  }

  // ---------- mouse: only the island catches it; everything else goes to the apps below ----------
  let hovering = false
  let hoverTimer: ReturnType<typeof setTimeout> | undefined
  let leaveTimer: ReturnType<typeof setTimeout> | undefined

  function inside(x: number, y: number): boolean {
    const W = innerWidth, v = rect.value, pad = 6
    if (mode === 'tucked') return Math.abs(x - W / 2) < 90 && y < 12
    const left = W / 2 - v.w / 2
    const inMain = x >= left - pad && x <= left + v.w + pad && y <= top0.value + v.h + pad
    const inSplit = splitW.value > 4 && x >= left - 8 - splitW.value && x < left && y <= top0.value + Math.min(v.h, 40)
    return inMain || inSplit
  }

  // hover intent (NN/g: 0.3–0.5 s): the island opens once the pointer slows down over it, not as it passes on its way
  // to a tab or a title bar at the top edge
  let speed = 0, lastMove = { x: 0, y: 0, t: 0 }
  function openIfResting() {
    if (!hovering) return
    if (speed > 0.6) { hoverTimer = setTimeout(openIfResting, 120); return } // px/ms: still moving fast
    if ((mode === 'resting' || mode === 'medium') && !extras?.strip && !holding()) open = true
  }
  /** a line you answer or that goes away by itself (a reminder, a notice, a meeting's Join): hovering leaves it in place
   * until it is answered or gone; a click still opens the island */
  const holding = () => mode === 'medium' && (medium === 'reminder' || medium === 'notice' || (medium === 'activity' && !!activity?.link))
  /** tucked, the island lets clicks through to the window below (pointing at it still brings it back) */
  const catching = () => hovering && mode !== 'tucked' && !extras?.strip // the game strip never takes the game's clicks

  function setHover(on: boolean) {
    if (on === hovering) return
    hovering = hover = on
    window.pebble.catchMouse(catching())
    clearTimeout(hoverTimer)
    if (on) {
      clearTimeout(leaveTimer)
      if (mode === 'tucked') hoverTimer = setTimeout(() => (tucked = false), 500)
      else if (view?.settings.island.openOn === 'hover' && (mode === 'resting' || mode === 'medium') && !holding()) hoverTimer = setTimeout(openIfResting, peeking ? 800 : 350) // resting, the peek comes first
    } else if (open) {
      leaveTimer = setTimeout(() => { if (!hovering && !shown.some(x => x.ask) && !typing() && !view?.chat?.messages.at(-1)?.actions?.some(d => d.state === 'waiting')) open = false }, 700)
    }
  }

  // while you type a reply or an answer, the page stays open even when the mouse wanders off
  const typing = () => document.hasFocus() && /^(INPUT|TEXTAREA)$/.test(document.activeElement?.tagName ?? '')

  // files dragged from Explorer: main lets the window catch the mouse while you drag over the island (drag watch)
  const hasFiles = (e: DragEvent) => !!e.dataTransfer?.types.includes('Files')
  addEventListener('dragover', e => { if (!hasFiles(e)) return; e.preventDefault(); e.dataTransfer!.dropEffect = 'copy'; if (!dropping) { dropping = true; kick() } })
  addEventListener('dragleave', e => { if (!e.relatedTarget) dropping = false })
  addEventListener('drop', e => {
    e.preventDefault()
    dropping = false
    const paths = window.pebble.pathsOf([...(e.dataTransfer?.files ?? [])])
    if (!paths.length) return
    act({ do: 'shelf.add', paths })
    kick(); say('love')
  })

  addEventListener('mousemove', e => {
    const now = performance.now(), dt = now - lastMove.t
    if (dt > 0) speed = dt > 200 ? 0 : Math.hypot(e.clientX - lastMove.x, e.clientY - lastMove.y) / dt
    lastMove = { x: e.clientX, y: e.clientY, t: now }
    setHover(inside(e.clientX, e.clientY))
    const follow = view?.settings.pip.followMouse ?? false
    const lx = follow ? Math.max(-100, Math.min(100, (e.clientX - pipAt.x) / 1.5)) : 0
    const ly = follow ? Math.max(-100, Math.min(100, (e.clientY - pipAt.y) / 0.8)) : 0
    if (Math.abs(lx - lookX.target) > 2 || Math.abs(ly - lookY.target) > 2) { lookX.target = lx; lookY.target = ly; wake() }
  })
  document.addEventListener('mouseleave', () => { setHover(false); lookX.target = lookY.target = 0; wake() })
  // poking Pip (a click right on him) never opens or closes the island
  addEventListener('pointerdown', e => { if (e.button === 0 && pipAt.r && Math.hypot(e.clientX - pipAt.x, e.clientY - pipAt.y) < pipAt.r) poke() }, true)
  let caught: boolean | undefined
  setInterval(() => { const c = catching(); if (c !== caught) { caught = c; window.pebble.catchMouse(c) } }, 1000) // never stuck catching clicks

  function onClick() {
    if (Date.now() - pokedAt < 400) return
    if (mode === 'tucked') tucked = false
    else if (mode === 'resting' || mode === 'medium') open = true
  }
  function onRightClick(e: MouseEvent) {
    e.preventDefault()
    tucked = !tucked
    open = false
  }

  // ---------- tips: each shown once, in the moment it is useful (Settings → General brings them back) ----------
  let tip = $state<'ask' | 'tuck' | 'drop' | null>(null)
  $effect(() => {
    if (!view || scene || tip) return
    const seen = view.settings.general.tipsSeen
    const next = mode === 'ask' && !seen.includes('ask') ? 'ask' : mode === 'open' && page === 'files' && (extras?.shelf.length ?? 0) > 0 && !seen.includes('drop') ? 'drop' : mode === 'open' && !seen.includes('tuck') ? 'tuck' : null
    if (next) { tip = next; window.pebble.act({ do: 'tip.seen', id: next }) }
  })
  // a tip stays until its moment is over
  $effect(() => { if ((tip === 'ask' && mode !== 'ask') || ((tip === 'tuck' || tip === 'drop') && mode !== 'open')) tip = null })

  // the ask card grows under the mouse at the top edge: clicks in its first 0.6 s were aimed at something else
  let askShownAt = 0
  $effect(() => { if (asking?.ask) { void asking.id; askShownAt = performance.now() } })
  const armed = () => performance.now() - askShownAt > 600

  // In test mode the pretend sessions change here; real ones go to the main process.
  const patchScene = (id: string, p: Partial<Session>) => (sceneSessions = sceneSessions.map(x => (x.id === id ? { ...x, ...p } : x)))

  function answer(id: string, a: Answer) {
    if (!(a.kind === 'permission' && a.choice === 'deny')) love()
    if (!scene) { window.pebble.answer(id, a); return }
    const denied = (a.kind === 'permission' && a.choice === 'deny') || (a.kind === 'plan' && !a.approve)
    patchScene(id, { ask: undefined, status: denied ? 'error' : 'running', detail: denied ? 'Denied' : a.kind === 'question' ? `Answered: ${Object.values(a.answers).join(', ')}` : 'Allowed' })
  }
  function reply(id: string, text: string) {
    love()
    if (scene) patchScene(id, { replyable: false, status: 'running', prompt: text, detail: text, message: undefined })
    else window.pebble.reply(id, text)
  }
  function dismiss(id: string) {
    if (scene) sceneSessions = sceneSessions.filter(x => x.id !== id)
    else window.pebble.dismiss(id)
  }
  function seen(ids: string[]) {
    if (scene) for (const id of ids) patchScene(id, { seenAt: Date.now() })
    else window.pebble.seen(ids)
  }
  function jump(id: string) { if (!scene) window.pebble.jump(id) }
  function openOn(id: string) { selected = id; open = true }
</script>

<canvas bind:this={canvas}></canvas>
{#if lapping && !reduced}<canvas class="lap" bind:this={lapCanvas}></canvas>{/if}

{#if view}
  <div class="sr-only" role="status">{said}</div>
  <div class="sr-only" role="alert">{alerted}</div>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
  <div class="clip" class:reduced bind:this={clip} role="region" aria-label={t('i.island.name')} onclick={onClick} oncontextmenu={onRightClick}
    title={mode === 'resting' || mode === 'medium' ? t('i.island.hint') : mode === 'tucked' ? t('i.island.tuckedHint') : undefined}>
    <div class="content mode-{mode}" dir={mode === 'open' && rtl ? 'rtl' : 'ltr'} class:micmuted={!!extras?.mic} class:agentic={agentLine} class:minimal={view.settings.island.compact === 'minimal'} bind:this={content} bind:offsetHeight={contentHeight} style:width="{target.w}px">
      {#if (mode === 'resting' || mode === 'medium') && extras?.mic}
        <!-- the microphone is muted for every app: a reminder while it is -->
        <div class="micoff" title={t('i.peek.micOff')} style:height="{mode === 'resting' ? view.settings.island.restingHeight : view.settings.island.height}px"><Icon name="micoff" size={12} /></div>
      {/if}
      {#if mode === 'resting' && chipCount}
        <!-- the resting island's chips, left and right of Pip -->
        <div class="chips" style:height="{view.settings.island.restingHeight}px">
          {#each chips as c, i (i)}
            <span class="chip" class:right={i === 1}>
              {#if c === 'time'}{new Date(now).toLocaleTimeString(locale(), { hour: 'numeric', minute: '2-digit' }).replace(/\s?([AP]M|ص|م)$/i, '')}
              {:else if c === 'battery' && battery}<span class:low={battery.level <= 15 && !battery.charging} class:charging={battery.charging}>{battery.level}%</span>
              {:else if c === 'cpu'}{extras?.system.cpu ?? 0}%<small>{t('i.home.cpuChip')}</small>
              {:else if c === 'ram'}{extras?.system.ram ?? 0}%<small>{t('i.home.ramChip')}</small>
              {:else if c === 'prayer' && extras?.prayer}{t(`prayer.${extras.prayer.name}`)} <small>{hhmm(extras.prayer.at)}</small>
              {:else if c.startsWith('widget:')}<span class="wchip">{chipText(c)}</span>{/if}
            </span>
          {/each}
        </div>
      {:else if peeking}
        <div class="chips peektime" style:height="{target.h}px">
          <span class="chip">{new Date(now).toLocaleTimeString(locale(), { hour: 'numeric', minute: '2-digit' })}</span>
          <span class="chip right quiet">{sky ?? new Date(now).toLocaleDateString(locale(), { weekday: 'short', day: 'numeric' })}</span>
        </div>
      {:else if mode === 'medium' && medium === 'strip' && extras}
        <!-- in a full-screen game: the time and the PC's load, small, clicks go to the game -->
        <div class="strip" style:height="24px">
          {#each view.settings.strip.items as item (item)}
            {@const sys = extras.system}
            {#if item === 'time'}<span>{hhmm(now)}</span>
            {:else if item === 'cpu'}<span>{t('i.home.cpuChip')} {sys.cpu}%</span>
            {:else if item === 'cpuTemp' && sys.cpuTemp != null}<span>{t('i.home.cpuChip')} {sys.cpuTemp}°</span>
            {:else if item === 'ram'}<span>{t('i.home.ramChip')} {sys.ram}%</span>
            {:else if item === 'gpu' && sys.gpu != null}<span>{t('i.strip.gpu')} {sys.gpu}%</span>
            {:else if item === 'gpuTemp' && sys.gpuTemp != null}<span>{t('i.strip.gpu')} {sys.gpuTemp}°</span>
            {:else if item === 'agent' && top && top.status !== 'ready'}<span class="agent"><StatusMark status={top.status} /> {top.project}</span>
            {:else if item === 'music' && extras.media?.playing}<span class="music">♪ {extras.media.title}</span>{/if}
          {/each}
        </div>
      {:else if mode === 'medium' && medium === 'reminder' && reminder}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="line reminder" role="alert" style:height="{view.settings.island.height}px" onclick={e => e.stopPropagation()}>
          <Icon name={reminder.wellness === 'water' ? 'water' : reminder.wellness === 'stand' ? 'stand' : 'check'} size={14} /><span class="title">{reminder.text}</span>
          <button class="small likely" onclick={() => remindDone('done')}>{t(reminder.wellness === 'water' ? 'i.well.drank' : 'i.todo.done')}</button>
          <button class="small" onclick={() => remindDone('snooze')}>{t(reminder.wellness ? 'i.well.later' : 'i.todo.snooze')}</button>
        </div>
      {:else if mode === 'medium' && medium === 'notice' && notice}
        <div class="line peek tone-{notice.tone ?? 'info'}" role="status" style:height="{target.h}px">
          <span class="ring" style:--p={notice.ring ?? 1}><span><Icon name={notice.icon} size={13} /></span></span>
          <span class="ptext"><b>{notice.title}</b>{#if notice.sub}<small>{notice.sub}</small>{/if}</span>
          {#if notice.value}<span class="pval">{notice.value}</span>{/if}
        </div>
      {:else if mode === 'medium' && medium === 'drop'}
        <div class="line" style:height="{view.settings.island.height}px"><Icon name="files" size={14} /><span class="title">{t('i.island.dropHere')}</span></div>
      {:else if mode === 'medium' && medium === 'music' && extras?.media}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="line music-line" style:height="{view.settings.island.height}px" onclick={e => { e.stopPropagation(); page = 'music'; open = true }}>
          {#if extras.art}<img class="mini-cover" src={extras.art} alt="" />{:else}<Icon name="music" size={14} />{/if}
          <span class="title lyric">
            {#key lyric || extras.media.title}
              <span class="roll" in:fly={{ y: reduced ? 0 : 12, duration: reduced ? 0 : 260 }}>
                {#if lyric && !reduced}{@const l = extras.lyrics![lyricAt]!}<Words text={lyric} elapsed={positionNow(extras.media, Date.now()) + 250 - l.t} length={(extras.lyrics![lyricAt + 1]?.t ?? l.t + 5000) - l.t} playing={extras.media.playing} />
                {:else}{lyric || extras.media.title}{/if}
              </span>
            {/key}
          </span>
          <Wave color={album ? `rgb(${album})` : 'var(--text)'} />
        </div>
      {:else if mode === 'medium' && medium === 'activity' && activity}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="line" style:height="{view.settings.island.height}px" onclick={e => { e.stopPropagation(); if (activity.link) act({ do: 'widget.open', plugin: activity.plugin, id: activity.id }); else { page = 'widgets'; open = true } }}>
          {#if activity.icon && !/^[a-z-]+$/.test(activity.icon)}<span>{activity.icon}</span>{:else}<Icon name={activity.icon ?? 'grid'} size={14} />{/if}
          <span class="title">{activity.title ? `${activity.title} · ` : ''}{activity.text}</span>
          {#if activity.since}<span class="count">{clock(now - activity.since)}</span>{/if}
          {#if activity.progress !== undefined}<span class="act-progress"><i style:width="{activity.progress}%"></i></span>{/if}
        </div>
      {:else if mode === 'medium' && medium === 'timer' && extras?.timers.length}
        {@const tm = extras.timers[0]!}
        <div class="line" style:height="{view.settings.island.height}px"><Icon name="focus" size={14} /><span class="title">{tm.name || t('i.timer.name')}</span>
          <span class="count">{clock(tm.endsAt - now)}{#if extras.timers.length > 1} +{extras.timers.length - 1}{/if}</span></div>
      {:else if mode === 'medium' && medium === 'focus' && extras?.focus}
        <div class="line" style:height="{view.settings.island.height}px"><Icon name="focus" size={14} /><span class="title">{t('i.island.focus', { time: clock(focusLeft(extras.focus, now) * 1000), state: extras.focus.left !== undefined ? t('i.home.paused') : t('i.home.left') })}</span></div>
      {:else if mode === 'medium' && top}
        <div class="line agent" class:big={bigDone} style:height="{target.h}px">
          {#if bigDone}
            <span class="ptext"><b>{top.project}</b><small>{detailText(top.detail) || t('i.status.done')}</small></span>
            <svg class="tick" viewBox="0 0 32 32" role="img" aria-label={t('i.status.done')}><circle cx="16" cy="16" r="13" pathLength="100" /><path d="M10 16.5l4.2 4.2L22.5 12" pathLength="100" /></svg>
          {:else}
            <b class="project">{top.project}</b>
            <span class="title">{detailText(top.detail) || t(`i.status.${top.status}`)}</span>
            {#if shown.length > 1}<span class="count">+{shown.length - 1}</span>{/if}
            {#if top.status === 'running' && top.startedAt}<span class="count since">{clock(now - top.startedAt)}</span>{/if}
            <StatusMark status={top.status} />
          {/if}
        </div>
      {:else if mode === 'ask' && asking?.ask}
        {@const s = asking}
        {@const ask = asking.ask}
        {@const waitingCount = shown.filter(x => x.ask).length}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="ask" class:big={bigAsk} onclick={e => e.stopPropagation()}>
          {#if tip === 'ask'}<div class="who tipline">{t('i.tip.ask', { keys: view.settings.general.toggleShortcut.replace('Control', 'Ctrl') })}</div>{/if}
          <div class="who">{AGENT_NAMES[s.agent]}{#if waitingCount > 1} · {t('i.ask.queue', { n: 1, total: waitingCount })}{/if}</div>
          {#if ask.kind === 'permission'}
            <div class="ask-text">{t('i.ask.wantsToUse', { project: s.project, tool: ask.tool })}<div class="detail code">{ask.summary}</div></div>
            <div class="buttons">
              <button class="yes" class:likely={!risky(ask.tool)} onclick={() => armed() && answer(s.id, { kind: 'permission', choice: 'allow' })}>{t('i.ask.allow')}</button>
              <button onclick={() => armed() && answer(s.id, { kind: 'permission', choice: 'deny' })}>{t('i.ask.deny')}</button>
            </div>
          {:else if ask.kind === 'question' && quick}
            <div class="ask-text">{t('i.ask.asks', { project: s.project })}<div class="detail strong">{quick.question}</div></div>
            <div class="buttons">
              {#each quick.options as o (o.label)}
                <button class:likely={recommended(o.label)} title={o.description} onclick={() => armed() && answer(s.id, { kind: 'question', answers: { [quick.question]: o.label } })}>{o.label}</button>
              {/each}
              <button onclick={() => openOn(s.id)}>{t('i.ask.other')}</button>
            </div>
          {:else}
            <div class="ask-text">{t(ask.kind === 'plan' ? 'i.ask.planFor' : 'i.ask.questionsFor', { project: s.project })}<div class="detail">{s.prompt ?? ''}</div></div>
            <div class="buttons"><button class="likely" onclick={() => openOn(s.id)}>{t(ask.kind === 'plan' ? 'i.ask.reviewPlan' : 'i.ask.answer')}</button></div>
          {/if}
        </div>
      {:else if mode === 'open'}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="pages" onclick={e => e.stopPropagation()}>
          <!-- the page tabs on top, where the pointer comes in; the page you are on shows its name -->
          <PageNav bind:page name={view.settings.pip.name} hidden={view.settings.island.hiddenPages} badges={{ agents: shown.some(x => x.ask || x.status === 'error') }} />
          {#key page + (sceneTab ?? '')}
            <div in:fly={{ x: reduced ? 0 : 24 * pageDir, duration: reduced ? 0 : 240, opacity: 0.15 }}>
              {#if page === 'agents'}
                <AgentsPage sessions={shown} usage={sceneUsage ?? view.usage} day={sceneDays ?? view.day} history={view.history} tab={sceneTab} awake={view.settings.features.keepAwake} onawake={on => act({ do: 'awake', on })} {now} bind:selected keys={{ allow: view.settings.general.allowShortcut, deny: view.settings.general.denyShortcut }}
                  onanswer={answer} onreply={reply} onjump={jump} ondismiss={dismiss} onseen={seen} />
              {:else if page === 'home' && extras}<HomePage sessions={shown} {extras} {widgets} day={view.day} usage={view.usage} update={view.update} {now} {act} go={p => (page = p)} />
              {:else if page === 'music' && extras}<MusicPage {extras} {now} {act} {reduced} color={album} />
              {:else if page === 'files' && extras}<FilesPage {extras} {now} {act} {reduced} />
              {:else if page === 'clipboard' && extras}<ClipboardPage {extras} {now} {act} enabled={view.settings.clipboard.enabled} />
              {:else if page === 'notes' && extras}<NotesPage notes={extras.notes} todos={extras.todos} {now} {act} />
              {:else if page === 'focus' && extras}<FocusPage focus={extras.focus} done={extras.focusDone} sound={view.settings.music.focusSound} {now} {act} />
              {:else if page === 'chat' && (sceneChat ?? view.chat)}<ChatPage chat={(sceneChat ?? view.chat)!} {act} {listen} heard={() => (listen = false)} sendVoice={view.settings.chat.voiceSend} name={view.settings.pip.name} {extras} quick={view.settings.quick} {reduced} onstage={at => (stage = at && content ? { x: at.x - content.getBoundingClientRect().left - target.w / 2, y: at.y - content.getBoundingClientRect().top } : null)} />
              {:else if page === 'widgets'}<WidgetsPage {widgets} connectors={view.connectors} {now} {act} />
              {/if}
            </div>
          {/key}
          {#if tip === 'tuck' || tip === 'drop'}<div class="tip" role="note">{t(`i.tip.${tip}`)}<button onclick={() => (tip = null)}>{t('i.tip.ok')}</button></div>{/if}
          {#if undo.text}<div class="undo" role="status">{undo.text}<button onclick={() => undo.take()}>{t('i.common.undo')}</button></div>{/if}
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  canvas { position: fixed; inset: 0; width: 100vw; height: 100vh; pointer-events: none; }
  canvas.lap { inset: 0 auto auto 0; z-index: 1; }
  .clip { position: fixed; left: 0; top: 0; overflow: hidden; cursor: default; will-change: transform; }
  .content { position: absolute; left: 0; top: 0; }
  .reduced .content { transition: opacity 0.15s ease-out; }

  .micoff { position: absolute; inset-inline-start: 12px; top: 0; z-index: 1; display: flex; align-items: center; color: var(--error); }
  .content.micmuted:not(.agentic) .line { padding-inline-start: 30px; } /* room for the muted mic */
  /* a peek: icon in a ring · title over a line · value */
  .peek { gap: 10px; }
  .peek .ring { --c: var(--running); width: 30px; height: 30px; flex: none; border-radius: 50%; display: grid; place-items: center;
    background: conic-gradient(var(--c) calc(var(--p) * 1turn), var(--surface3) 0); }
  .peek .ring > span { width: 24px; height: 24px; border-radius: 50%; display: grid; place-items: center; background: var(--background); color: var(--c); }
  .peek.tone-ok .ring { --c: var(--done); }
  .peek.tone-warn .ring { --c: var(--question); }
  .ptext { flex: 1; min-width: 0; display: flex; flex-direction: column; line-height: 1.25; }
  .ptext b, .ptext small { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .ptext small { color: var(--muted); font-size: 0.82em; }
  .pval { flex: none; font-weight: 700; font-size: 1.15em; font-variant-numeric: tabular-nums; }
  /* minimal: the small island keeps its signs only (the words are a hover or a click away) */
  .content.minimal .line:not(.peek) .title, .content.minimal .line:not(.peek) .count { display: none; }
  .content.minimal .line:not(.peek) { gap: 12px; }
  .reminder button.small { padding: 3px 10px; font-size: 0.82em; flex: none; }
  .strip .agent, .strip .music { display: inline-flex; align-items: center; gap: 5px; max-width: 180px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .strip { display: flex; align-items: center; justify-content: center; gap: 14px; font-size: 0.78em; font-variant-numeric: tabular-nums; color: var(--muted); padding-inline-end: 30px; }
  .strip > span { white-space: nowrap; }
  .who { font-size: 0.78em; color: var(--muted); margin-bottom: 2px; }
  .who.tipline { color: var(--accent-text); }
  .tip, .undo { display: flex; align-items: center; gap: 12px; align-self: center; width: fit-content; margin: 0 auto 6px; padding: 5px 6px 5px 14px; border-radius: var(--r-pill); }
  .tip { box-shadow: var(--edge); background: color-mix(in srgb, var(--accent) 22%, transparent); font-size: 0.86em; }
  .undo { background: var(--sheet) var(--surface1); box-shadow: var(--edge), var(--lift); font-size: 0.88em; }
  .tip button, .undo button { padding: 3px 12px; }
  .line { display: flex; align-items: center; gap: 10px; padding: 0 56px 0 16px; }
  .title { flex: 1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .count { color: var(--muted); font-size: 0.85em; }
  .since { font-variant-numeric: tabular-nums; }
  /* an agent's line: Pip in front, the project, what it does, how long */
  .line.agent { padding: 0 16px 0 54px; gap: 8px; }
  .line.agent.big { padding-left: 62px; font-size: 1.08em; }
  .line.agent .title { color: color-mix(in srgb, var(--text) 78%, transparent); }
  .project { font-weight: 600; flex: none; max-width: 45%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .content.minimal .project { display: none; }
  .content.minimal .line.agent { justify-content: flex-end; }
  .content.agentic .micoff { inset-inline-start: auto; right: 14px; }
  .content.agentic.micmuted .line { padding-right: 36px; }
  /* done: the ring draws itself, then the tick */
  .tick { width: 30px; height: 30px; flex: none; fill: none; stroke: var(--done); stroke-width: 2.6; stroke-linecap: round; stroke-linejoin: round; }
  .tick * { stroke-dasharray: 100; }
  .tick circle { animation: draw 0.7s 0.2s var(--ease) backwards; }
  .tick path { animation: draw 0.35s 0.65s ease-out backwards; }
  @keyframes draw { from { stroke-dashoffset: 100; opacity: 0; } }

  .ask { padding: 12px 16px 14px; }
  .ask.big { padding: 18px 20px 18px 116px; min-height: 124px; }
  .ask.big .ask-text { padding-right: 0; font-size: 1.16em; font-weight: 600; }
  .ask.big .detail { font-size: 0.88em; font-weight: 400; margin-top: 4px; }
  .ask.big .who { color: color-mix(in srgb, var(--question) 75%, var(--text)); }
  .detail.code { font-family: 'Cascadia Mono', Consolas, monospace; }
  .ask-text { padding-right: 52px; line-height: 1.35; text-align: left; } /* Arabic lines too: the card keeps its shape */
  .detail { color: var(--muted); overflow-wrap: anywhere; max-height: 4.1em; overflow: hidden; }
  .detail.strong { color: var(--text); }
  .chips { display: flex; justify-content: space-between; align-items: center; padding: 0 14px; font-size: 0.92em; font-weight: 600; font-variant-numeric: tabular-nums; }
  .chip { min-width: 40px; display: inline-flex; align-items: baseline; gap: 3px; }
  .chip.right { justify-content: flex-end; }
  .chip small { font-size: 0.7em; color: var(--muted); font-weight: 500; }
  .chip .low { color: var(--error); }
  .chip .charging { color: var(--done); }
  .music-line { cursor: pointer; }
  .mini-cover { width: 22px; height: 22px; border-radius: 6px; object-fit: cover; flex: none; }
  .lyric { position: relative; height: 1.4em; overflow: hidden; }
  .wchip { max-width: 110px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; }
  .act-progress { width: 60px; height: 4px; border-radius: 2px; background: var(--surface3); overflow: hidden; flex: none; }
  .act-progress i { display: block; height: 100%; background: var(--accent); }
  .roll { position: absolute; inset: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .buttons { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 12px; }
  .buttons button { flex: 1; min-height: 34px; }
  .buttons button:not(:global(.likely, .yes)), .tip button, .undo button, .reminder button:not(:global(.likely)) { box-shadow: var(--edge); }
  .chip.quiet { color: var(--muted); font-weight: 400; }
  .peektime { padding: 0 20px; font-size: 1.04em; }
</style>
