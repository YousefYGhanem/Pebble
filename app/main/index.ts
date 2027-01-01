import fs from 'node:fs'
import { execFile, spawn } from 'node:child_process'
import path from 'node:path'
import { app, BrowserWindow, clipboard, dialog, globalShortcut, ipcMain, nativeImage, nativeTheme, Notification, powerMonitor, powerSaveBlocker, safeStorage, screen, shell, utilityProcess } from 'electron'
import { CH, type Answer, type IslandState, type Usage } from '../shared/ipc'
import { SCENES, type Scene } from '../shared/island'
import { AGENT_NAMES, type Agent, type Session } from '../shared/state'
import { initLog, logger } from './log'
import { Store, writeJsonAtomic } from './store'
import type { Settings } from '../shared/settings'
import { Hub, keyAnswer, loadToken } from './agents/hub'
import { adapters, type Adapter } from './agents/registry'
import { backgroundIds } from './agents/claude'
import * as terminals from './agents/terminals'
import { createIsland, islandDisplay, placeIsland } from './island'
import { FullscreenWatch } from './fullscreen'
import { Native, nativeExe } from './native'
import { History } from './history'
import { Today } from './today'
import { restLevel, type RestLevel } from './rest'
import { emptyDay, forecast, usageAlerts, type UsageWindow } from '../shared/today'
import { freshWellness, wellnessAnswer, wellnessCheck } from '../shared/wellness'
import { appName, countTime, freshScreen, topApps, type ScreenDay } from '../shared/screentime'
import { LANG_NAMES } from '../shared/quick'
import { speechLanguage } from '../shared/speech'
import { Voices } from './voices'
import { findCity, nextPrayer } from './prayer'
import { PipStore } from './pip'
import { ACHIEVEMENTS, wearable } from '../shared/pip'
import { buildTray, trayStatus } from './tray'
import { SettingsWindow } from './settings-window'
import { pipTools } from './ai/actions'
import { Extras, validAction } from './extras'
import { DropServer } from './extras/drop'
import { allowInFirewall, checkReach } from './extras/reach'
import { FocusGuard, guardPage, guardPreload } from './extras/guard'
import { diskLow, emptyExtras } from '../shared/extras'
import { stopPort } from './connectors/ports'
import { sharedSpawner, type Child } from './connectors/shared'
import { ConnectorHost } from './connectors/host'
import { describePermissions } from '../shared/connectors'
import { languageFor, speak, spoken, translate, translateOr } from '../shared/i18n'
import { Chat } from './ai/chat'
import { diagnose } from './diagnostics'
import { Updater } from './updater'
import { DshWatch, use as useDsh } from './agents/dsh'
import { readCodexUsage } from './agents/codex-usage'
import { fetchPlanUsage } from './agents/claude-usage'
import { applyWord, FIX_PROMPT, parseFixes, readWord } from './ai/word'
import { ChatApps, loadExtensionKey } from './chatapps'
import { PROVIDERS, type ProviderId } from '../shared/chat'

app.setName('Pebble')
process.env.PATH = terminals.mendPath(process.env.PATH ?? '')
app.setAppUserModelId('dev.pebble.app') // Windows shows "Pebble" on its notifications
// The Store version keeps its data in %USERPROFILE%\.pebble: a packaged app's writes to AppData are virtualized, and
// the coding tools that read its hook token and scripts run outside the package
if (process.windowsStore) app.setPath('userData', path.join(app.getPath('home'), '.pebble'))
const userData = app.getPath('userData')
const logFile = initLog(path.join(userData, 'logs'))
const log = logger('app')
const RUNNING = path.join(userData, 'running')

// `Pebble.exe --quit`: ends the running Pebble (through its single-instance lock) and never starts one itself.
if (process.argv.includes('--quit')) { app.requestSingleInstanceLock(); app.exit(0) }

// `electron . --remove-hooks` (or Pebble.exe --remove-hooks; the uninstaller runs it): take Pebble out of every agent and
// shell, stop starting with Windows, and quit. Your settings in userData stay.
if (process.argv.includes('--remove-hooks')) {
  for (const a of adapters({ port: 0, token: '', nativeExe: '' })) try { a.remove() } catch (err) { log.error(a.name, err) }
  const docs = app.getPath('documents')
  for (const sh of terminals.shells(docs)) try { terminals.remove(sh, docs) } catch (err) { log.error(sh, err) }
  app.setLoginItemSettings({ openAtLogin: false })
  log.info('Pebble removed from every agent and shell')
  app.exit(0)
}

// the made-up state the capture and record modes show (no real sessions, usage or files)
const sampleState = (): IslandState => ({ sessions: [], settings: store.settings, theme: store.theme, usage: { claude: { fiveHour: { used: 64, resetsAt: 0 }, sevenDay: { used: 22, resetsAt: 0 } } }, widgets: [], connectors: [], history: [], pip: { done: 12, achievements: [], custom: [], sleepy: false, playing: false }, extras: emptyExtras(), chat: { provider: 'Claude Code', ready: true, messages: [], busy: false }, update: null, day: { today: { ...emptyDay(Date.now()), tasks: 6, seconds: 5400, files: 14, agents: { claude: { tasks: 6, seconds: 5400 } }, spent: { claude: { unit: '%', base: 20, prev: 31, acc: 0 } } }, yesterday: null } })

// `electron . --record=<folder>`: plays <folder>/timeline.json ([["scene", ms], ...]) in an off-screen island and
// saves 30 fps frames to <folder>/frames/00000.png..., then quits (clips for the site and posts; like --capture).
const recordDir = process.argv.find(a => a.startsWith('--record='))?.slice(9)
if (recordDir) {
  app.whenReady().then(async () => {
    const timeline = JSON.parse(fs.readFileSync(path.join(recordDir, 'timeline.json'), 'utf8')) as [Scene, number][]
    const win = createIsland(store.settings, true)
    ipcMain.on(CH.ready, () => win.webContents.send(CH.state, sampleState()))
    await new Promise<void>(r => win.webContents.once('did-finish-load', () => r()))
    const agent = process.argv.find(a => a.startsWith('--record-agent='))?.slice(15)
    if (agent) { const u = new URL(win.webContents.getURL()); u.searchParams.set('agent', agent); await win.loadURL(u.toString()) }
    await new Promise(r => setTimeout(r, 1500)) // hello
    win.webContents.setFrameRate(60)
    let last: Electron.NativeImage | null = null
    win.webContents.on('paint', (_e, _dirty, img) => { last = img })
    win.webContents.invalidate()
    const out = path.join(recordDir, 'frames'); fs.rmSync(out, { recursive: true, force: true }); fs.mkdirSync(out, { recursive: true })
    const frames: Buffer[] = []
    const total = timeline.reduce((a, [, ms]) => a + ms, 0)
    const start = Date.now()
    let at = 0, next = 0
    // one frame per 1/30 s of wall time: a frame with no new paint repeats the last one
    const tick = setInterval(() => {
      const t = Date.now() - start
      while (next < timeline.length && t >= at) { win.webContents.send(CH.scene, timeline[next]![0]); at += timeline[next]![1]; next++ }
      const want = Math.floor(t / (1000 / 30))
      while (last && frames.length <= want) frames.push(last.toPNG())
    }, 10)
    await new Promise(r => setTimeout(r, total + 200))
    clearInterval(tick)
    frames.forEach((f, i) => fs.writeFileSync(path.join(out, `${String(i).padStart(5, '0')}.png`), f))
    app.exit(0)
  })
}

// `electron . --capture=<folder>`: renders every test scene off-screen into <folder>/<scene>.png and quits.
// Nothing shows on screen, no hooks are installed and no server starts (screenshot checks, docs).
const captureDir = process.argv.find(a => a.startsWith('--capture='))?.slice(10)
if (captureDir) {
  app.whenReady().then(async () => {
    const win = createIsland(store.settings, true)
    ipcMain.on(CH.ready, () => win.webContents.send(CH.state, sampleState()))
    await new Promise<void>(r => win.webContents.once('did-finish-load', () => r()))
    await new Promise(r => setTimeout(r, 1500)) // hello
    fs.mkdirSync(captureDir, { recursive: true })
    for (const s of Object.keys(SCENES)) {
      if (s === 'bye' || s === 'hello' || s === 'jelly') continue
      win.webContents.send(CH.scene, s)
      await new Promise(r => setTimeout(r, 1400))
      fs.writeFileSync(path.join(captureDir, `${s}.png`), (await win.webContents.capturePage()).toPNG())
    }
    const gallery = new BrowserWindow({ width: 720, height: 360, show: false, webPreferences: { offscreen: true } })
    await gallery.loadFile(path.join(__dirname, '../renderer/pip-gallery/index.html'))
    await new Promise(r => setTimeout(r, 500))
    fs.writeFileSync(path.join(captureDir, 'pip-gallery.png'), (await gallery.webContents.capturePage()).toPNG())
    const settings = settingsWin.open(true)
    await new Promise(r => setTimeout(r, 1500))
    fs.writeFileSync(path.join(captureDir, 'settings.png'), (await settings.webContents.capturePage()).toPNG())
    const welcome = settingsWin.openWelcome(true)
    await new Promise(r => setTimeout(r, 1500))
    fs.writeFileSync(path.join(captureDir, 'welcome.png'), (await welcome.webContents.capturePage()).toPNG())
    app.exit(0)
  })
} else if (recordDir) { /* recording, above */ } else if (!app.requestSingleInstanceLock()) app.exit(0)
else {
  // a run that doesn't end through Quit leaves this file behind: the log says so (for Settings → Report a problem)
  if (fs.existsSync(RUNNING)) log.error('the last run did not quit normally (a crash, a killed process, or Windows shutting down)')
  try { fs.writeFileSync(RUNNING, String(process.pid)) } catch {}
}

/** secrets on this PC, encrypted for your Windows account (DPAPI) */
const vault = {
  encrypt: (v: string) => safeStorage.encryptString(v).toString('base64'),
  decrypt: (v: string) => safeStorage.decryptString(Buffer.from(v, 'base64'))
}

/** Pebble's icons (build/icons, made by npm run icon): next to the app once installed. */
const iconFile = (name: string) => app.isPackaged ? path.join(process.resourcesPath, 'icons', name) : path.join(app.getAppPath(), 'build', 'icons', name)

let island: BrowserWindow | undefined
let scene: Scene | null = null
const store = new Store(userData)
// theme "auto": Windows' light or dark mode, also when it changes
store.prefersDark = () => nativeTheme.shouldUseDarkColors
store.load()
// a new install starts in Windows' own language, when Pebble speaks it
try {
  const file = path.join(userData, 'settings.json')
  const mine = fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, 'utf8')) as { general?: { welcomed?: boolean; language?: string } } : {}
  const language = languageFor(app.getPreferredSystemLanguages())
  if (!mine.general?.welcomed && !mine.general?.language && language !== 'en') store.update({ general: { language } })
} catch (err) { log.warn('language not chosen:', (err as Error).message) }
speak(store.settings.general.language)
/** A change from a click (tray, shortcut, island): settings.json that fails its checks can't take it, so say so instead of throwing. */
function save(patch: unknown) {
  try { store.update(patch) }
  catch (err) { log.warn('setting not saved:', (err as Error).message); toast(tr('m.settingsBroken'), (err as Error).message, undefined, undefined, { settings: 'advanced' }) }
}
// 0.5.0: the chat's default became the free AI. Someone who already used Pebble keeps Claude Code (the old default),
// so nothing they type starts going to a new service without them choosing it.
try {
  const mine = JSON.parse(fs.readFileSync(path.join(userData, 'settings.json'), 'utf8')) as { general?: { welcomed?: boolean }; chat?: { provider?: string } }
  if (mine.general?.welcomed && !mine.chat?.provider) store.update({ chat: { provider: 'claude-cli' } })
} catch { /* a new install: nothing to keep */ }
nativeTheme.on('updated', () => { if (store.settings.theme === 'auto') { store.load(); store.emit('change') } })
const token = loadToken(userData)
const chat = new Chat(userData, vault, () => ({ ...store.settings.chat, name: store.settings.pip.name }), undefined,
  () => (store.settings.chat.actions ? pipTools({ state: () => extras.state, act: a => extras.act(a), sessions: () => hub.list(), widgets: () => [...connectors.widgets.values()] }) : []))
const hub = new Hub(token, {
  answerPermissions: () => store.settings.agents.claude.answerPermissions,
  webhook: (plugin, key, body) => connectors.deliver(plugin, key, body),
  extension: (key, body): unknown => chatApps.fromExtension(key, body)
})
// Connectors (docs/PLUGINS.md): built-in ones next to the app (sharing one process), yours in userData/plugins (one each)
const connectors = new ConnectorHost({
  dataDir: userData,
  builtInDir: app.isPackaged ? path.join(process.resourcesPath, 'plugins') : path.join(app.getAppPath(), 'plugins'),
  spawn: sharedSpawner(() => utilityProcess.fork(path.join(__dirname, 'connector-runner.js'), [], { serviceName: 'Pebble connector', stdio: 'ignore' }) as unknown as Child),
  vault,
  approve: async m => {
    const r = await dialog.showMessageBox({
      type: 'question', title: 'Pebble', buttons: [tr('i.ask.allow'), tr('allow.no')], defaultId: 1, cancelId: 1, noLink: true,
      message: tr('allow.title', { name: m.name }),
      detail: `${m.description}\n\n${tr('allow.may')}\n• ${describePermissions(m).join('\n• ')}\n\n${tr('allow.warn')}`
    })
    return r.response === 0
  },
  windows: () => native.request('windows.list'),
  stopPort,
  city: () => store.settings.prayer.city
})
const history = new History(userData)
const today = new Today(userData)
const pip = new PipStore(userData)
let sleepy = false
const native = new Native(nativeExe(app.getAppPath(), app.isPackaged))
const extras = new Extras(userData, native, () => store.settings)
const extensionKey = loadExtensionKey(userData)
/** words for the tray and notifications, in your language */
const tr = (key: string, vars?: Record<string, string | number>) => translate(store.settings.general.language, key, vars)
const extensionDir = app.isPackaged ? path.join(process.resourcesPath, 'extensions', 'chat') : path.join(app.getAppPath(), 'extensions', 'chat')
// DeepSeek Harness: followed through its session logs (switched on and off like the other agents)
useDsh(new DshWatch({ event: e => hub.ingest(e, 'dsh'), usage: u => hub.setUsage('dsh', u) }))
const chatApps = new ChatApps(hub, extensionKey, { native, followed: () => store.settings.chatApps.desktop, resting: () => rest === 'deep' || rest === 'off', problem: (title, body) => toast(title, body) })
const drop = new DropServer(() => extras.state.shelf, app.getPath('downloads'))
const guard = new FocusGuard(native, () => store.settings, () => !!extras.state.focus && extras.state.focus.left === undefined && !extras.state.focus.break, guardPreload(), guardPage)
const fullscreen = new FullscreenWatch(native)
// The helper as agents' hooks and terminals run it. A Store install lives in WindowsApps, where other programs cannot
// start an exe: they get a copy in Pebble's data folder (real files there: build/appxmanifest.xml), refreshed per version.
let hookExePath: string | undefined
function hookExe(): string {
  const exe = nativeExe(app.getAppPath(), app.isPackaged)
  if (!process.windowsStore) return exe
  if (hookExePath) return hookExePath
  const copy = path.join(userData, 'native', app.getVersion(), 'pebble-native.exe')
  try { if (!fs.existsSync(copy)) { fs.mkdirSync(path.dirname(copy), { recursive: true }); fs.copyFileSync(exe, copy) } return (hookExePath = copy) }
  catch (err) { log.warn('helper copy for hooks:', (err as Error).message); return exe }
}
// the Translate and Fix in Word questions still running (a newer one, or closing the panel, ends them)
let translateJob: AbortController | undefined, wordJob: AbortController | undefined
const agents = () => adapters({ port: store.settings.server.port, token, nativeExe: hookExe() })
const documents = () => app.getPath('documents')
let shownAnyway = false // you opened the island yourself while a game runs: it stays until the game ends

const fromIsland = (e: Electron.IpcMainEvent) => !!island && !island.isDestroyed() && e.sender === island.webContents
const send = (channel: string, ...args: unknown[]) => { if (island && !island.isDestroyed()) island.webContents.send(channel, ...args) }

// coalesced (a burst of changes is one message) and skipped when nothing changed: each state the island gets is a
// clone, a re-render and a frame
let pushTimer: NodeJS.Timeout | undefined, lastState = ''
function push(force = false) {
  if (force) lastState = ''
  pushTimer ??= setTimeout(sendState, 40) // also paces a streaming chat reply
}
function sendState() {
  pushTimer = undefined
  const state: IslandState = { sessions: hub.list(), settings: store.settings, theme: store.theme, usage: hub.usage, history: history.items,
    pip: { done: pip.stats.done, achievements: pip.stats.achievements, custom: pip.custom, sleepy, playing: !!extras.state.media?.playing && rest !== 'off' },
    // a long copy is kept whole here; the list shows its start
    extras: { ...extras.state, clipboard: extras.state.clipboard.map(c => (c.text.length > 300 ? { ...c, text: c.text.slice(0, 300) } : c)), drop: drop.state },
    widgets: [...connectors.widgets.values()], connectors: connectors.list(), chat: chat.state(), day: today.view(),
    update: updater.status.state === 'ready' ? updater.status.version : null }
  const json = JSON.stringify(state)
  if (json === lastState) return
  lastState = json
  updateTrayStatus()
  send(CH.state, state)
}

// Windows notifications; a click opens the island on that session. Kept referenced until closed (a collected
// notification loses its click handler).
const toasts = new Set<Notification>()
/**
 * kind: where it comes from (Settings → Notifications switches each off); none: a problem with Pebble, always shown.
 * settings: a click opens Settings on that tab (a problem says where to fix it).
 */
function toast(title: string, body: string, sessionId?: string, link?: string, o: { kind?: keyof Settings['features']['notify']; settings?: string } = {}) {
  const f = store.settings.features
  if (!f.toasts || (o.kind && !f.notify[o.kind]) || !Notification.isSupported()) return
  const n = new Notification({ title, body: body.slice(0, 200), silent: true }) // the island makes its own sound
  toasts.add(n)
  n.on('click', () => {
    if (link && /^https?:\/\//.test(link)) void shell.openExternal(link)
    else if (o.settings) settingsWin.open(false, o.settings)
    else { bringBack(); send(CH.expand, sessionId) }
  })
  n.on('close', () => toasts.delete(n))
  n.show()
}

const agentName = (s: Session) => (s.agent === 'cli' ? s.project : AGENT_NAMES[s.agent]) + (s.provider ? ` (${s.provider})` : '')

let schedulePrayer = () => {}
let applyScreen = () => {}
let wellnessAnswerHandler: (what: 'water' | 'stand', done: boolean) => void = () => {}
/** Game mode: hidden while something covers the island's screen, unless you brought it back yourself. */
const inGame = () => store.settings.island.gameMode && fullscreen.current === islandDisplay(store.settings).id
/** a question came during a full-screen game: the island shows as its thin line until it is answered */
let peeking = false
function updateVisibility() {
  if (!island) return
  // the game strip: a slim line instead of nothing (Settings → Island → Game strip)
  const strip = inGame() && store.settings.island.gameStrip && !shownAnyway && !peeking
  extras.setStrip(strip)
  const hide = inGame() && !shownAnyway && !peeking && !strip
  if (hide && island.isVisible()) island.hide()
  if (!hide && !island.isVisible()) island.showInactive()
  // over a full-screen game or video: games set their own window always-on-top too, and Windows puts the one activated
  // last in front. So the island goes back to the top of that group now, and every 2 s while it shows over the game.
  const over = inGame() && !hide
  if (over) raise()
  if (over && !raising) raising = setInterval(raise, 2000)
  if (!over && raising) { clearInterval(raising); raising = undefined }
}
let raising: NodeJS.Timeout | undefined
function raise() {
  if (!island || island.isDestroyed() || !island.isVisible()) return
  island.setAlwaysOnTop(false)
  island.setAlwaysOnTop(true, 'screen-saver') // back in at the top of the always-on-top windows
  island.moveTop()
}

/** The island is on screen, neither tucked away nor hidden by game mode: what it shows needs no Windows notification. */
const islandSeen = () => !!island && island.isVisible() && !tucked

// "done" notifications only when the island is out of sight; several within 3 s become one
let doneBatch: Session[] = [], doneTimer: NodeJS.Timeout | undefined
function toastDone(s: Session) {
  if (islandSeen()) return
  doneBatch.push(s)
  doneTimer ??= setTimeout(() => {
    const b = doneBatch
    doneBatch = []; doneTimer = undefined
    if (b.length === 1) toast(tr('m.isDone', { agent: agentName(b[0]!), project: b[0]!.project }), b[0]!.message?.split('\n')[0] || b[0]!.detail, b[0]!.id, undefined, { kind: 'done' })
    else toast(tr('m.manyDone', { n: b.length }), b.map(x => `${agentName(x)} · ${x.project}`).join('\n'), b[0]!.id, undefined, { kind: 'done' })
  }, 3000)
}

function bringBack() {
  if (island && !island.isVisible()) { shownAnyway = true; updateVisibility() }
}

/** Phone drop: is this network Private, and does the firewall let Pebble in? (Windows blocks the phone otherwise.) */
async function checkDrop() {
  const r = await checkReach(process.execPath).catch(() => null)
  if (!r) return
  drop.setBlocked(r.profile === 'Public' ? 'public' : r.allowed ? undefined : 'firewall')
  log.info(`phone drop: network ${r.profile}, firewall ${r.allowed ? 'allows' : 'has no rule for'} ${path.basename(process.execPath)}`)
}

function toggleIsland() { bringBack(); island?.focus(); send(CH.toggle) } // the keyboard comes along (Esc gives it back)
/** Opens the island on a page, with the keyboard (listen: start voice typing in its message box). */
function showPage(page: string, listen = false) { bringBack(); island?.focus(); send(CH.page, page, listen) }

/** Screen buddy: shows Pip a window. Its picture (and the text OCR reads on it) goes with your next chat message. */
async function look(w: { hwnd: number; pid?: number; title?: string; process?: string } | null) {
  if (!w?.hwnd) { chat.attach(undefined); return }
  const image = `look-${Date.now()}.png`, file = path.join(chat.folder, image)
  const hide = !!island?.isVisible()
  try {
    if (w.pid) { await native.request('window.focus', { hwnd: w.hwnd, pid: w.pid }); await new Promise(r => setTimeout(r, 250)) }
    if (hide) { island!.hide(); await new Promise(r => setTimeout(r, 120)) } // the island is not part of the picture
    await native.request('window.capture', { hwnd: w.hwnd, file })
  } catch (err) { log.warn('look at a window:', (err as Error).message); toast(tr('m.couldNotLook', { name: store.settings.pip.name }), tr('m.couldNotLookBody')); return }
  finally { if (hide) island!.showInactive() }
  // big screens: at most 1568 px on the long side (what vision models take in without shrinking it themselves)
  const img = nativeImage.createFromPath(file), { width, height } = img.getSize()
  if (Math.max(width, height) > 1568) fs.writeFileSync(file, (width >= height ? img.resize({ width: 1568 }) : img.resize({ height: 1568 })).toPNG())
  const text = await native.request<string>('ocr.file', { file }).catch(() => '')
  chat.attach({ title: w.title ?? '', process: w.process ?? '', image, text })
}

async function buddy() {
  const p = screen.dipToScreenPoint(screen.getCursorScreenPoint())
  const w = await native.request<{ hwnd: number; title: string; process: string } | null>('window.fromPoint', { x: Math.round(p.x), y: Math.round(p.y) }).catch(() => null)
  if (!w) { toast(tr('m.buddy'), tr('m.buddyHint')); return }
  await look(w)
  showPage('chat')
}

/** Reads text aloud with Windows' voices (the island plays it). */
// natural voices (Piper, offline): an optional download, started by choosing "Natural" in Settings → Pip's chat
const voices = new Voices(path.join(userData, 'voices'), () => settingsWin.push())
async function say(text: string) {
  const file = path.join(chat.folder, 'say.wav')
  const plain = text.replace(/```[\s\S]*?```/g, ' (code) ').replace(/[`*_#>|]/g, '').slice(0, 5000)
  const language = speechLanguage(plain)
  const play = () => send(CH.play, `data:audio/wav;base64,${fs.readFileSync(file).toString('base64')}`)
  try {
    // a natural voice of the message's own language; the first time for a language it downloads (about 60 MB)
    // chosen before the engine became a download (0.5.0 shipped it): it downloads now, Windows reads meanwhile
    if (store.settings.chat.voice === 'natural' && voices.state === 'missing') void voices.install()
    if (store.settings.chat.voice === 'natural' && voices.available) {
      if (!voices.has(language)) toast(tr('m.voiceDownloading'), tr('m.voiceDownloadingBody'), undefined, undefined, { kind: 'extras' })
      const ok = await voices.speak(plain, language, file).catch(err => { log.warn('natural voice:', (err as Error).message); return false })
      if (ok) { play(); return }
    }
    // Windows' own voice of that language (its default voice reads other languages' words badly)
    await native.request('speech.say', { text: plain, file, language })
    play()
  } catch (err) {
    log.warn('say:', (err as Error).message)
    send(CH.play, null)
    toast(tr('m.speechFailed'), tr('m.speechFailedBody'))
  }
}
function toggleTuck() { bringBack(); send(CH.tuck) }
/** the microphone for every app at once; the island shows a muted mic until it is back on */
function toggleMic() { native.request('mic.mute', {}).catch(err => log.warn('mic:', err.message)) }

function connected(a: Adapter) {
  try { return a.installed() } catch (err) { log.error(a.name, err); return false }
}

/** Connects or disconnects an agent; a config file that can't be read or written comes back as the message to show. */
/** Terminals added earlier, rewritten when their block is out of date (Pebble moved, or 'Notify after' changed). */
function refreshTerminals() {
  const docs = documents(), hook = { nativeExe: hookExe(), minSeconds: store.settings.terminals.minSeconds }
  for (const sh of terminals.shells(docs)) try { if (terminals.refresh(sh, hook, docs)) log.info(`terminal ${sh}: brought up to date`) } catch (err) { log.warn(`terminal ${sh}:`, (err as Error).message) }
}

function setConnected(a: Adapter, on: boolean): string | undefined {
  try {
    if (!on) a.remove()
    else if (a.install() === false) log.info(`${a.name}: you set this up yourself, Pebble leaves it alone`)
    log.info(`${a.name} ${on ? 'connected' : 'disconnected'}`)
  } catch (err) { log.error(`${a.name}:`, err); return `${a.name}: ${(err as Error).message}` }
  save({ agents: { [a.id]: { enabled: on } } }) // remembered: an agent you switched off stays off
  refreshTray()
  return undefined
}

function setTerminal(sh: terminals.Shell, on: boolean) {
  try {
    on ? terminals.install(sh, { nativeExe: hookExe(), minSeconds: store.settings.terminals.minSeconds }, documents()) : terminals.remove(sh, documents())
    log.info(`terminal ${sh}: ${on ? 'added' : 'removed'} (open a new terminal)`)
  } catch (err) { log.error(`terminal ${sh}:`, err) }
  refreshTray()
}

const shortcuts: Record<string, string> = {}
/** shortcuts another app already holds (Settings says so next to them) */
const takenShortcuts = new Set<string>()
function answerByKey(yes: boolean) {
  const k = keyAnswer(hub.list(), yes)
  if (k) hub.answer(k.id, k.answer)
}

/** All of them each time: those that changed are let go first, so two can swap their keys. */
function bindShortcuts(list: [name: string, keys: string, fn: () => void][]) {
  // one that was taken is tried again (what held it may have let go), and is never ours to unregister
  const todo = list.filter(([name, keys]) => shortcuts[name] !== keys || takenShortcuts.has(name))
  for (const [name] of todo) if (shortcuts[name] && !takenShortcuts.has(name)) globalShortcut.unregister(shortcuts[name]!)
  for (const [name, keys, fn] of todo) {
    shortcuts[name] = keys
    takenShortcuts.delete(name)
    if (keys && !globalShortcut.register(keys, fn)) { takenShortcuts.add(name); log.warn(`shortcut ${keys} is taken by another app`) }
  }
}

function applySettings() {
  const s = store.settings
  app.setLoginItemSettings({
    openAtLogin: s.general.startWithWindows,
    // during development Pebble runs as "electron.exe <folder>": pass the folder along
    args: app.isPackaged ? [] : [app.getAppPath()]
  })
  bindShortcuts([
    ['toggle', s.general.toggleShortcut, toggleIsland],
    ['tuck', s.general.tuckShortcut, toggleTuck],
    ['buddy', s.general.buddyShortcut, () => void buddy()],
    ['voice', s.general.voiceShortcut, () => showPage('chat', true)],
    ['strip', s.general.stripShortcut, () => save({ island: { gameStrip: !store.settings.island.gameStrip } })], // the game strip on or off
    ['quick', s.general.quickShortcut, () => showPage('chat')], // Pip's page, ready to type
    ['mic', s.general.micShortcut, toggleMic],
    // answer an agent from anywhere, without the mouse
    ['allow', s.general.allowShortcut, () => answerByKey(true)],
    ['deny', s.general.denyShortcut, () => answerByKey(false)]
  ])
  chatApps.apply()
  updater.apply()
  if (island) placeIsland(island, s)
  s.island.gameMode ? fullscreen.start() : fullscreen.stop()
  extras.applySettings()
  guard.apply()
  updateVisibility()
  applyRest()
  applyAwake()
}

// ---------- resting: away, a full-screen game, on battery (settings: features.rest) ----------
let onBattery = false, tucked = false, rest: RestLevel = 'awake'
function applyRest() {
  const level = restLevel({ away: sleepy, game: fullscreen.current !== null, battery: onBattery, tucked }, store.settings.features.rest)
  if (level === rest) return
  rest = level
  log.info(`tools ${level === 'awake' ? 'awake' : `resting (${level})`}`)
  extras.setRest(level)
  connectors.pause(level !== 'awake')
  native.watch('drag', level !== 'deep' && level !== 'off', 'drop-target') // nobody drags files onto it while away, in a game or tucked
  applyScreen()
}

// ---------- the PC stays awake while an agent works (Settings → Notifications; plugged in only) ----------
let awakeId: number | undefined
function applyAwake() {
  const want = store.settings.features.keepAwake && !onBattery && hub.list().some(s => s.status === 'running' && s.agent !== 'cli' && s.agent !== 'web')
  if (want === (awakeId !== undefined)) return
  if (want) awakeId = powerSaveBlocker.start('prevent-app-suspension') // the screen may still turn off
  else { powerSaveBlocker.stop(awakeId!); awakeId = undefined }
  log.info(want ? 'the PC stays awake: an agent works' : 'the PC may sleep again')
}

// ---------- usage alerts: 75%, 90% and 100% of a CLI's session or week, and when a nearly full one starts over ----------
/** A time as people say it: the hour within a day, the weekday with it further away. */
const whenText = (at: number) => at - Date.now() < 20 * 3_600_000 ? new Date(at).toLocaleTimeString(store.settings.general.language, { hour: '2-digit', minute: '2-digit' })
  : new Date(at).toLocaleString(store.settings.general.language, { weekday: 'long', hour: '2-digit', minute: '2-digit' })
const resets = new Map<string, { at: number; timer: NodeJS.Timeout }>()
/** A limit at 90% or more: you hear when it starts over. */
function waitForReset(agent: Agent, u: Usage) {
  for (const w of ['fiveHour', 'sevenDay', 'spend'] as UsageWindow[]) {
    const l = u[w], key = `${agent}:${w}`, known = resets.get(key)
    if (!l || l.used < 90 || l.resetsAt <= Date.now() || Math.abs((known?.at ?? 0) - l.resetsAt) < 60_000) continue
    clearTimeout(known?.timer)
    // a month's limit is further away than a timer can count (24.8 days): the next report plans it
    if (l.resetsAt - Date.now() > 24 * 86_400_000) continue
    const timer = setTimeout(() => {
      resets.delete(key)
      if (!store.settings.features.usageAlerts) return
      toast(tr('m.usageFresh', { agent: AGENT_NAMES[agent], window: tr(`m.window.${w}`) }), tr('m.usageFreshBody'))
      send(CH.notice, { kind: 'usageReset', agent: AGENT_NAMES[agent], window: w })
      push(true)
    }, l.resetsAt - Date.now() + 1000)
    resets.set(key, { at: l.resetsAt, timer })
  }
}
const alerted = new Map<string, number>()
function usageAlert(agent: Agent, prev: Usage | undefined, next: Usage) {
  if (!store.settings.features.usageAlerts) return
  for (const a of usageAlerts(prev, next)) {
    // the status line and Anthropic's own reading can differ by a point or two: one alert per level and window
    const once = `${agent}:${a.window}:${Math.round(a.resetsAt / 600_000)}`
    if ((alerted.get(once) ?? 0) >= a.level) continue
    alerted.set(once, a.level)
    const lang = store.settings.general.language
    const at = new Date(a.resetsAt)
    const when = a.window === 'fiveHour' ? at.toLocaleTimeString(lang, { hour: '2-digit', minute: '2-digit' })
      : at.toLocaleString(lang, { weekday: 'long', hour: '2-digit', minute: '2-digit' })
    const key = a.level >= 100 ? 'm.usageReached' : a.window === 'fiveHour' ? 'm.usageSession' : a.window === 'sevenDay' ? 'm.usageWeek' : 'm.usageSpend'
    const fullAt = a.level < 100 ? forecast(next[a.window], a.window, Date.now())?.fullAt : null
    const full = fullAt ? whenText(fullAt) : undefined
    toast(tr(key, { agent: AGENT_NAMES[agent], n: a.level, window: tr(`m.window.${a.window}`) }), [full && tr('m.usageFull', { when: full }), a.resetsAt && tr('m.usageResets', { when })].filter(Boolean).join(' · '))
    send(CH.worry)
    // and a peek on the island: a ring as full as the limit is used
    send(CH.notice, { kind: 'usage', agent: AGENT_NAMES[agent], window: a.window, level: a.level, when: a.resetsAt ? when : '', full })
  }
}

function playScene(s: Scene | null) {
  scene = s
  bringBack()
  send(CH.scene, s)
  refreshTray()
}

const updater = new Updater(() => store.settings.general.updates)

const settingsWin = new SettingsWindow({
  view: () => ({
    shortcutsTaken: [...takenShortcuts],
    voiceEngine: { state: voices.state, error: voices.failed || undefined },
    version: app.getVersion(),
    settings: store.settings,
    theme: store.theme,
    themes: Object.entries(store.themes()).map(([id, t]) => ({ id, name: t.name })),
    displays: screen.getAllDisplays().map((d, i) => ({ id: d.id, label: d.label || tr('island.screenN', { n: i + 1, size: `${d.size.width}×${d.size.height}` }) })),
    agents: agents().map(a => ({ id: a.id, name: a.name, available: a.available(), connected: connected(a) })),
    terminals: terminals.shells(documents()).map(sh => ({ id: sh, on: terminals.installed(sh, documents()), file: terminals.profileFile(sh, documents()) })),
    connectors: connectors.list().map(c => ({ ...c, webhook: connectors.webhookUrl(c.id, store.settings.server.port), fields: connectors.fields(c.id) })),
    chipWidgets: [...connectors.widgets.values()].filter(w => w.kind === 'chip').map(w => ({ id: `widget:${w.plugin}/${w.id}`, label: `${w.plugin}: ${w.text}` })),
    pip: { done: pip.stats.done, wearable: wearable(pip.stats.done, new Date()), custom: pip.custom.map(c => c.id) },
    chatKeys: Object.fromEntries(PROVIDERS.filter(p => p.key).map(p => [p.id, chat.hasKey(p.id)])),
    extension: { key: extensionKey, folder: extensionDir, port: store.settings.server.port },
    update: updater.status,
    scene
  }),
  update: patch => { try { store.update(patch) } catch (err) { return (err as Error).message } },
  findCity: async name => {
    const c = await findCity(name, store.settings.general.language).catch(() => null)
    if (!c) return tr('prayer.notFound', { name })
    save({ prayer: { city: c.city, lat: c.lat, lng: c.lng } })
  },
  editTheme: tokens => { try { store.editTheme(tokens) } catch (err) { return (err as Error).message } },
  toggleAgent: id => { const a = agents().find(x => x.id === id); return a && setConnected(a, !connected(a)) },
  toggleTerminal: id => { const sh = terminals.shells(documents()).find(x => x === id); if (sh) setTerminal(sh, !terminals.installed(sh, documents())) },
  toggleConnector: id => connectors.setEnabled(id, !connectors.list().find(c => c.id === id)?.enabled),
  setConnector: (id, key, value) => connectors.setSetting(id, key, value),
  webhook: id => connectors.webhookUrl(id, store.settings.server.port),
  paths: { settings: store.file, themes: store.themesDir, log: logFile, connectors: connectors.configFile, plugins: connectors.userDir, outfits: pip.outfitsDir, extension: extensionDir },
  clearHistory: () => { history.clear(); push() },
  // what the NSIS uninstaller does with --remove-hooks; the Store's uninstall runs nothing of Pebble's, so it is a button
  removeEverywhere: () => {
    for (const a of agents()) if (connected(a)) setConnected(a, false)
    for (const sh of terminals.shells(documents())) if (terminals.installed(sh, documents())) setTerminal(sh, false)
    log.info('Pebble removed from every agent and shell (Settings)')
  },
  playScene,
  setChatKey: (p, key) => chat.setKey(p as ProviderId, key),
  icon: () => iconFile(`${store.settings.general.icon}.ico`),
  updates: updater,
  chatModels: () => ({ provider: store.settings.chat.provider, list: chat.models() }),
  diagnose: () => diagnose({
    version: app.getVersion(), port: store.settings.server.port, nativeExe: hookExe(),
    agents: agents().map(a => ({ name: a.name, available: a.available(), connected: connected(a) })),
    connectors: connectors.list(), chat: chat.state(), extensionSeen: chatApps.seen,
    cli: store.settings.chat.provider === 'claude-cli' ? ['claude'] : store.settings.chat.provider === 'codex-cli' ? ['codex'] : []
  })
})

/** "Pebble · 2 agents working · 1 needs you" (the tray's tooltip) */
function updateTrayStatus() {
  const list = hub.list()
  const asks = list.filter(s => s.ask).length, working = list.filter(s => s.status === 'running').length
  trayStatus(['Pebble', working ? tr('m.tray.working', { n: working }) : '', asks ? tr('m.tray.asks', { n: asks }) : '', tucked ? tr('m.tray.isTucked') : ''].filter(Boolean).join(' · '))
}

/** Call after anything the tray or the Settings window shows has changed. */
function refreshTray() {
  const u = updater.status
  const f = store.settings.features
  buildTray({
    toggleIsland, toggleTuck, openSettings: () => settingsWin.open(), reportProblem: () => settingsWin.open(false, 'report'), t: tr, tucked,
    update: u.state === 'ready' ? { version: u.version, install: () => updater.install() } : undefined,
    switches: [
      { label: tr('m.tray.notifications'), checked: f.toasts, click: () => save({ features: { toasts: !f.toasts } }) },
      { label: tr('m.tray.sounds'), checked: f.sound, click: () => save({ features: { sound: !f.sound } }) }
    ]
  }, iconFile(`${store.settings.general.icon}-tray.ico`))
  updateTrayStatus()
  settingsWin.push()
}

ipcMain.on(CH.ready, e => { if (fromIsland(e)) { push(true); if (scene) send(CH.scene, scene) } })
ipcMain.on(CH.release, e => { if (fromIsland(e) && island?.isFocused()) island.blur() })
ipcMain.on(CH.tucked, (e, on: unknown) => {
  if (!fromIsland(e) || tucked === (on === true)) return
  tucked = on === true
  applyRest(); refreshTray()
  settingsWin.islandDid(tucked ? 'tuck' : 'back')
})
let islandOpen = false
ipcMain.on(CH.opened, (e, on: unknown) => {
  if (!fromIsland(e) || islandOpen === (on === true)) return
  islandOpen = on === true
  settingsWin.islandDid(islandOpen ? 'open' : 'close')
})
ipcMain.on(CH.catchMouse, (e, on: unknown) => {
  if (!fromIsland(e)) return
  islandWants = on === true
  applyCatch()
})
/** Only well-formed answers from the island reach an agent. */
function validAnswer(a: unknown): a is Answer {
  const o = a as Record<string, unknown>
  if (!o || typeof o !== 'object') return false
  if (o.kind === 'permission') return o.choice === 'allow' || o.choice === 'always' || o.choice === 'deny'
  if (o.kind === 'question') return !!o.answers && typeof o.answers === 'object' && Object.values(o.answers).every(v => typeof v === 'string')
  if (o.kind === 'plan') return typeof o.approve === 'boolean' && (o.feedback === undefined || typeof o.feedback === 'string')
  return false
}

ipcMain.on(CH.answer, (e, id: unknown, a: unknown) => {
  if (fromIsland(e) && typeof id === 'string' && validAnswer(a) && !hub.answer(id, a)) log.info('that question was already answered elsewhere')
})
ipcMain.on(CH.reply, (e, id: unknown, text: unknown) => {
  if (fromIsland(e) && typeof id === 'string' && typeof text === 'string') void reply(id, text.slice(0, 20000))
})
/** Your reply from the island. Typed into the agent's own terminal when Pebble knows it, so the agent gets it as your
 *  message: a reply that arrives through its Stop hook, Claude Code marks as hook output, and Claude rightly does not
 *  take instructions from that. With no terminal (the Claude app), or if typing fails, the hook carries it as before. */
// Claude Code's background sessions (claude --bg, agent view) run with no terminal. Which they are comes from
// `claude agents --json`, asked once for each Claude session that has no window; `claude attach` opens one.
const checkedBackground = new Set<string>()
let backgroundTimer: NodeJS.Timeout | undefined
function checkBackground() {
  const todo = hub.list().filter(s => s.agent === 'claude' && !s.windowPid && !checkedBackground.has(s.id))
  if (!todo.length || backgroundTimer) return
  backgroundTimer = setTimeout(() => {
    backgroundTimer = undefined
    for (const s of todo) checkedBackground.add(s.id)
    execFile('claude agents --json', { shell: true, windowsHide: true, timeout: 20_000 }, (err, out) => {
      if (err) { log.warn('claude agents:', err.message); return }
      for (const id of backgroundIds(out)) hub.markBackground(id)
    })
  }, 3000) // after its window hook has had its chance
}
/** A background session, opened in a new terminal (the default terminal app). */
function attachBackground(id: string) {
  if (!/^[\w-]{8,64}$/.test(id)) return
  // attach takes the job id: the session id's first 8 characters (as `claude --bg` prints it); cmd /k keeps the window
  // (Ctrl+Z drops back to it, and an error stays readable)
  spawn('cmd.exe', ['/c', `start "Claude" cmd /k claude attach ${id.slice(0, 8)}`], { detached: true, stdio: 'ignore', windowsHide: true, windowsVerbatimArguments: true }).unref()
}

async function reply(id: string, text: string) {
  const s = hub.sessions.get(id)
  const words = text.replace(/\s*\n\s*/g, ' ').trim() // one line: Enter sends it
  // a background session has no terminal to type into: it opens in one, with your reply copied to paste and send
  if (s?.background && words) {
    clipboard.writeText(text.trim())
    attachBackground(id)
    toast(tr('m.replyAttach'), tr('m.replyAttachBody', { project: s.project }), undefined, undefined, { kind: 'asks' })
    return
  }
  // the Claude app: it does not show other programs which session is on screen (UI Automation sees almost nothing of
  // it), so Pebble cannot make sure a reply lands in the right one. Your reply is copied and the app comes to the front:
  // you paste it into that session and send it, as you. The Stop hook keeps waiting and lets go when you send it.
  if (s?.agent === 'claude' && hub.waiting(id) && words && (!s.windowPid || /^claude$/i.test(s.windowProcess ?? ''))) {
    clipboard.writeText(text.trim())
    const app = native.available ? (await native.request<{ hwnd: number; pid: number; process: string }[]>('windows.list').catch(() => [])).find(w => /^claude$/i.test(w.process)) : undefined
    if (app) native.request('window.focus', { hwnd: app.hwnd, pid: app.pid }).catch(() => {})
    toast(tr('m.replyCopied'), tr('m.replyCopiedBody', { project: s.project }), undefined, undefined, { kind: 'asks' })
    return
  }
  if (s?.windowPid && hub.waiting(id) && words && native.available) {
    try {
      // in VS Code or Cursor, the exact terminal tab first, so the typing lands there
      if (await showEditorTab(s)) await new Promise(r => setTimeout(r, 600))
      await native.request('window.type', { pid: s.windowPid, hwnd: s.windowHandle ?? 0, text: words })
      hub.reply(id, words, true)
      return
    } catch (err) { log.warn('reply by typing:', (err as Error).message) }
  }
  hub.reply(id, text)
}
ipcMain.on(CH.jump, (e, id: unknown) => {
  if (!fromIsland(e) || typeof id !== 'string') return
  const s = hub.sessions.get(id)
  if (s?.background) { attachBackground(id); return }
  if (!s?.windowPid) return
  native.request('window.focus', { pid: s.windowPid, hwnd: s.windowHandle ?? 0 }).catch(err => log.warn('jump:', err.message))
  void showEditorTab(s).catch(() => {})
})

/** In VS Code or Cursor, Pebble's extension shows the exact terminal tab (the one whose shell runs the agent). */
async function showEditorTab(s: Session): Promise<boolean> {
  const scheme = editorScheme(s.windowProcess)
  if (!scheme || !s.pidChain?.length || !editorExtension(scheme)) return false
  await shell.openExternal(`${scheme}://pebble.pebble/focus?pids=${s.pidChain.join(',')}`)
  return true
}

/** The URL scheme of the editor that runs a session (VS Code, Insiders, Cursor), or null. */
function editorScheme(process?: string): string | null {
  if (!process) return null
  if (/^code$/i.test(process)) return 'vscode'
  if (/^code - insiders$/i.test(process)) return 'vscode-insiders'
  if (/^cursor$/i.test(process)) return 'cursor'
  return null
}

/** Pebble's extension is installed in that editor (else opening its URL would only show an error there). */
function editorExtension(scheme: string): boolean {
  const dir = path.join(app.getPath('home'), scheme === 'cursor' ? '.cursor' : scheme === 'vscode-insiders' ? '.vscode-insiders' : '.vscode', 'extensions')
  try { return fs.readdirSync(dir).some(n => n.toLowerCase().startsWith('pebble.pebble-')) } catch { return false }
}
ipcMain.on(CH.seen, (e, ids: unknown) => {
  if (fromIsland(e) && Array.isArray(ids)) hub.seen(ids.filter((x): x is string => typeof x === 'string'))
})
ipcMain.on(CH.dismiss, (e, id: unknown) => {
  if (fromIsland(e) && typeof id === 'string') hub.dismiss(id)
})
ipcMain.on(CH.act, (e, a: unknown) => {
  if (!fromIsland(e) || !validAction(a)) return
  if (a.do === 'drop.start') {
    drop.start().then(checkDrop).catch(err => {
      log.warn('phone drop:', err.message)
      toast(tr('m.drop'), tr(/EADDRINUSE/.test(err.message) ? 'm.dropPortBusy' : 'm.dropFailed'), undefined, undefined, { settings: 'advanced' })
    })
    return
  }
  if (a.do === 'drop.allow') {
    allowInFirewall(process.execPath)
    // look again for a minute: the rule is there once you said yes to Windows' prompt
    let tries = 0
    const again = setInterval(() => { void checkDrop(); if (++tries >= 20 || !drop.state?.blocked) clearInterval(again) }, 3000)
    return
  }
  if (a.do === 'drop.network') { void shell.openExternal('ms-settings:network-status'); return }
  if (a.do === 'drop.stop') { drop.stop(); return }
  if (a.do === 'settings.open') { settingsWin.open(false, a.tab); return }
  if (a.do === 'quick.translate') {
    // Pip's chat provider, as one question; only the latest one is shown
    const job = { key: `${a.to}|${a.text}`, system: `Translate the user's text into ${LANG_NAMES[a.to] ?? a.to}${a.to === 'en' ? '' : ' (into English when it is that language already)'}. Reply with the translation only: no quotes, notes or explanations.`, text: a.text }
    if (!job.text.trim()) return
    if (extras.state.translated?.key === job.key && extras.state.translated.text) return
    extras.state.translated = { key: job.key }
    push()
    // a newer text to translate ends the one still running
    translateJob?.abort()
    const ctl = (translateJob = new AbortController())
    chat.complete(job.system, job.text, ctl.signal)
      .then(text => ({ key: job.key, text: text.trim() }), (err: Error) => ({ key: job.key, error: err.message }))
      .then(r => { if (extras.state.translated?.key === job.key) { extras.state.translated = r; push() } })
    return
  }
  if (a.do === 'update.install') { updater.install(); return }
  if (a.do === 'wellness') { wellnessAnswerHandler(a.what, a.done); return }
  if (a.do === 'mic.toggle') { toggleMic(); return }
  if (a.do === 'power') { native.request('power.set', { mode: a.mode }).then(() => extras.readPower()).catch(err => log.warn('power:', err.message)); return }
  if (a.do === 'focus.sound') { save({ music: { focusSound: a.sound } }); return }
  if (a.do === 'tip.seen') { const seen = store.settings.general.tipsSeen; if (!seen.includes(a.id)) save({ general: { tipsSeen: [...seen, a.id] } }); return }
  if (a.do === 'chat.send') { void chat.send(a.text); return }
  if (a.do === 'chat.undo') { void chat.undo(a.id); return }
  if (a.do === 'chat.answer') { chat.answer(a.id, a.yes); return }
  if (a.do === 'chat.stop') { chat.stop(); return }
  if (a.do === 'chat.clear') { chat.clear(); return }
  if (a.do === 'chat.signIn') {
    // its own sign-in, in a console window you can see (it opens the browser to log in)
    const cmd = store.settings.chat.provider === 'codex-cli' ? 'codex login' : 'claude auth login'
    spawn('cmd.exe', ['/c', `start "Sign in" cmd.exe /k ${cmd}`], { detached: true, stdio: 'ignore', windowsVerbatimArguments: true }).unref()
    return
  }
  if (a.do === 'chat.windows') {
    native.request<{ hwnd: number; pid: number; title: string; process: string }[]>('windows.list')
      .then(ws => chat.pick(ws.filter(w => w.pid !== process.pid).slice(0, 20).map(({ hwnd, title, process }) => ({ hwnd, title, process }))))
      .catch(err => log.warn('windows:', err.message))
    return
  }
  if (a.do === 'chat.look') {
    if (!a.hwnd) { chat.attach(undefined); return }
    native.request<{ hwnd: number; pid: number; title: string; process: string }[]>('windows.list')
      .then(ws => look(ws.find(w => w.hwnd === a.hwnd) ?? null)).then(() => showPage('chat')).catch(() => {})
    return
  }
  // closing the panel, or checking again, ends the check still running (its CLI or request too)
  if (a.do === 'word.close') { wordJob?.abort(); chat.setWord(undefined); return }
  if (a.do === 'word.check') {
    wordJob?.abort()
    const ctl = (wordJob = new AbortController())
    chat.setWord({ doc: '', fixes: [], busy: true })
    void (async () => {
      try {
        const d = await readWord()
        if (ctl.signal.aborted) return
        chat.setWord({ doc: d.name, fixes: [], busy: true })
        chat.setWord({ doc: d.name, fixes: parseFixes(await chat.complete(FIX_PROMPT, d.text, ctl.signal), d.text), busy: false })
      } catch (err) { if (!ctl.signal.aborted) chat.setWord({ doc: chat.word?.doc ?? '', fixes: [], busy: false, error: (err as Error).message }) }
    })()
    return
  }
  if (a.do === 'word.apply') {
    const w = chat.word
    if (!w || w.busy) return
    const picked = a.picks.map(i => w.fixes[i]).filter(f => !!f)
    chat.setWord({ ...w, busy: true })
    applyWord(picked)
      .then(r => chat.setWord({ ...w, busy: false, fixes: [], done: tr(r.missed ? 'x.word.doneMissed' : 'x.word.done', { n: r.applied, missed: r.missed }) }))
      .catch(err => chat.setWord({ ...w, busy: false, error: (err as Error).message }))
    return
  }
  if (a.do === 'chat.dictate') { native.request('input.dictate').catch(err => log.warn('dictate:', err.message)); return }
  if (a.do === 'chat.say') { const m = chat.messages.find(x => x.at === a.at && x.role === 'assistant'); if (m) void say(m.text); else send(CH.play, null); return }
  if (a.do === 'awake') { save({ features: { keepAwake: a.on } }); return }
  if (a.do === 'widget.act') { connectors.act(a.plugin, a.id, a.row, a.button); return }
  if (a.do === 'widget.open') {
    const w = connectors.widgets.get(`${a.plugin}/${a.id}`), link = a.row === undefined ? w?.link : w?.rows?.find(r => r.id === a.row)?.link
    if (link && /^https?:\/\//.test(link)) void shell.openExternal(link)
    return
  }
  if (a.do === 'shelf.drag') {
    // dragging a file out of the island into another app
    const f = extras.state.shelf.find(x => x.path === a.path)
    if (f && fs.existsSync(f.path)) e.sender.startDrag({ file: f.path, icon: f.icon ? nativeImage.createFromDataURL(f.icon).resize({ width: 48 }) : nativeImage.createEmpty() })
    return
  }
  extras.act(a).catch(err => log.warn(`${a.do}:`, (err as Error).message))
})

// Dropping files on the island: the window lets clicks through, so Windows would give the drop to the app below. While
// you drag (left button down) over the island's area, the window catches the mouse so it receives the drop.
let catchingDrag = false
/** the island catches the mouse while the pointer is on it (its own say), or while a file is dragged over it (the drag
 * watch): both, so the end of one never switches off the other (a click is a button press the drag watch sees too) */
let islandWants = false
function applyCatch() { if (island && !island.isDestroyed()) island.setIgnoreMouseEvents(!(islandWants || catchingDrag), { forward: true }) }
native.on('drag', (c: { x: number; y: number } | null) => {
  if (!island || island.isDestroyed()) return
  const b = island.getBounds()
  const p = c ? screen.screenToDipPoint({ x: c.x, y: c.y }) : null
  const over = !!p && p.y >= b.y && p.y <= b.y + 90 && Math.abs(p.x - (b.x + b.width / 2)) <= 260
  if (over !== catchingDrag) { catchingDrag = over; applyCatch() }
})

// Goodbye: the island plays its closing animation before Pebble really quits (at most 1.5 s).
let leaving = false
app.on('before-quit', e => {
  if (leaving || !island || island.isDestroyed() || !island.isVisible()) return
  e.preventDefault()
  leaving = true
  const done = () => { clearTimeout(timer); ipcMain.removeListener(CH.byeDone, done); app.quit() }
  const timer = setTimeout(done, 1500)
  ipcMain.once(CH.byeDone, done)
  send(CH.bye)
})

// Starting Pebble again opens the island. `--scene=<name>` (or --scene=off) plays a test scene instead;
// `--settings` opens Settings; `--quit` ends the running Pebble (the uninstaller and tests use it).
app.on('second-instance', (_e, argv) => {
  if (argv.includes('--quit')) { app.quit(); return }
  if (argv.includes('--settings')) { settingsWin.open(); return }
  if (argv.includes('--welcome')) { settingsWin.openWelcome(); return }
  const arg = argv.find(a => a.startsWith('--scene='))?.slice(8)
  if (arg === undefined) toggleIsland()
  else playScene(arg in SCENES ? (arg as Scene) : null)
})
app.on('child-process-gone', (_e, d) => { if (d.reason !== 'clean-exit') log.error('process gone', d.type, d.reason, d.exitCode) })
process.on('uncaughtExceptionMonitor', err => log.error('uncaught', err))
app.on('window-all-closed', () => {}) // the island lives in the tray; only Quit ends Pebble
app.on('will-quit', () => { fs.rmSync(RUNNING, { force: true }); hub.close(); drop.stop(); connectors.stopAll(); fullscreen.stop(); native.stop(); globalShortcut.unregisterAll() })

app.on('web-contents-created', (_e, wc) => {
  wc.on('will-navigate', e => e.preventDefault())
  // a crashed page (the island, Settings) comes back by itself, unless it crashes again within 10 s
  let crashed = 0
  wc.on('render-process-gone', (_e, d) => {
    if (d.reason === 'clean-exit') return
    log.error(`page crashed: ${wc.getURL().split('/').slice(-2).join('/')}`, d.reason, d.exitCode)
    if (Date.now() - crashed > 10000 && !wc.isDestroyed()) { crashed = Date.now(); wc.reload() }
  })
  wc.setWindowOpenHandler(({ url }) => { if (/^https?:\/\//.test(url)) void shell.openExternal(url); return { action: 'deny' } })
})

app.whenReady().then(async () => {
  if (captureDir || recordDir) return
  native.start()
  // Pip dances while music plays, and falls asleep when you are away
  extras.start()
  native.watch('drag', true, 'drop-target') // applyRest switches it off while resting
  extras.on('change', () => { push(); guard.apply() }) // the focus timer started, paused or ended
  extras.on('peak', (p: number) => send(CH.peak, p))
  extras.on('notice', (n: { kind: string; text?: string }) => {
    // a task's reminder always shows (peeks can be off); it also goes to Windows' notifications
    if (n.kind === 'todo') { bringBack(); send(CH.notice, n); toast(tr('m.todoDue'), n.text ?? '', undefined, undefined, { kind: 'extras' }) }
    else if (n.kind === 'timer') { bringBack(); send(CH.notice, n); toast(tr('m.timerDone'), n.text || tr('m.timerDoneBody'), undefined, undefined, { kind: 'extras' }) }
    else if (n.kind === 'battery') {
      const b = n as unknown as { name: string; level: number; critical: boolean }
      if (store.settings.features.peeks) send(CH.notice, n)
      // at 10% a notification too: a peek is easy to miss
      if (b.critical) toast(tr('m.batteryLow', { name: b.name }), tr('m.batteryLowBody', { n: b.level }), undefined, undefined, { kind: 'extras' })
    }
    else if (store.settings.features.peeks) send(CH.notice, n)
  })
  extras.on('focus-done', (seconds: number, wasBreak: boolean) => toast(tr(wasBreak ? 'i.focus.breakOver' : 'm.focusOver'), wasBreak ? '' : tr('m.focusOverBody', { n: Math.round(seconds / 60) }), undefined, undefined, { kind: 'extras' }))
  drop.on('change', push)
  chat.on('answered', (text: string) => { if (store.settings.chat.readAloud) void say(text) })
  // an answer streams in many small pieces: only the chat goes over, at most ~20 times a second; the whole state (and
  // Settings) follows once it is done
  let chatTimer: NodeJS.Timeout | undefined
  chat.on('change', () => {
    if (!chat.state().busy) { clearTimeout(chatTimer); chatTimer = undefined; push(); settingsWin.push(); return }
    chatTimer ??= setTimeout(() => { chatTimer = undefined; send(CH.chat, chat.state()) }, 50)
  })
  connectors.discover()
  connectors.loadConfig()
  void connectors.startAll()
  connectors.on('change', () => { push(); refreshTray() })
  connectors.on('notify', (n: { title: string; body: string; link?: string }) => toast(n.title, n.body, undefined, n.link, { kind: 'connectors' }))
  // your edits to connectors.json apply right away (a secret you typed in moves to encrypted storage)
  let connectorsTimer: NodeJS.Timeout | undefined
  fs.watch(userData, (_e, name) => { if (name === 'connectors.json') { clearTimeout(connectorsTimer); connectorsTimer = setTimeout(() => void connectors.reload(), 300) } })
  fs.watch(connectors.userDir, () => { clearTimeout(connectorsTimer); connectorsTimer = setTimeout(() => { connectors.discover(); void connectors.reload(); refreshTray() }, 500) })
  drop.on('received', (paths: string[]) => { void extras.shelve(paths); toast(tr('m.fromPhone'), paths.map(p => path.basename(p)).join(', '), undefined, undefined, { kind: 'extras' }) })
  setInterval(() => {
    const now = powerMonitor.getSystemIdleTime() >= store.settings.pip.sleepAfterMinutes * 60
    if (now !== sleepy) { sleepy = now; push(); applyRest(); applyScreen(); if (!now) void planUsage() }
  }, 3_000).unref() // cheap: the tools wake within a few seconds of your return
  // your own outfits: dropping an SVG in the folder shows it right away
  try { fs.watch(pip.outfitsDir, () => { pip.loadOutfits(); refreshTray(); push() }) } catch {}
  log.info(`Pebble ${app.getVersion()} starting, data in ${userData}`)
  try { await hub.listen(store.settings.server.port) }
  catch (err) { log.error(`port ${store.settings.server.port} is in use; agents cannot reach Pebble`, err) }
  // connect every agent found on this PC that you have not switched off (and bring older installs up to date)
  for (const a of agents()) if (store.settings.agents[a.id].enabled && a.available() && !connected(a)) setConnected(a, true)
  // terminals added earlier run the helper from where Pebble is now (it may have moved, or the Store copy changed version)
  refreshTerminals()
  // the Store keeps one helper copy per version: older ones go once the terminals point at this one
  if (process.windowsStore) try {
    const dir = path.join(userData, 'native')
    for (const v of fs.readdirSync(dir)) if (v !== app.getVersion()) fs.rmSync(path.join(dir, v), { recursive: true, force: true })
  } catch {}

  island = createIsland(store.settings)
  island.once('ready-to-show', () => { placeIsland(island!, store.settings); island!.showInactive() })
  // the screen was plugged in or out, or its size or scale changed
  for (const ev of ['display-added', 'display-removed', 'display-metrics-changed'] as const) {
    screen.on(ev as 'display-added', () => { if (island) placeIsland(island, store.settings); refreshTray() })
  }
  hub.on('change', () => {
    push()
    applyAwake()
    checkBackground()
    // the question that peeked into the game is answered: out of the way again
    if (peeking && !hub.list().some(s => s.ask)) { peeking = false; send(CH.peek, false); updateVisibility() }
  })
  // prayer times: worked out here; one timer for the next one, set again after it and when the settings change
  let prayerTimer: NodeJS.Timeout | undefined
  schedulePrayer = () => {
    clearTimeout(prayerTimer)
    const p = store.settings.prayer
    if (!p.enabled || p.lat === null || p.lng === null) { if (extras.state.prayer) { extras.state.prayer = null; push() } return }
    const next = nextPrayer(p.lat, p.lng, p.method, p.madhab, Date.now())
    extras.state.prayer = next
    push()
    prayerTimer = setTimeout(() => {
      // a timer that waited out a sleep, or the 24 h cap: no news, just look again
      const late = Date.now() - next.at
      if (late < -5_000 || late > 120_000) { schedulePrayer(); return }
      send(CH.notice, { kind: 'prayer', name: next.name })
      bringBack()
      if (p.notify) toast(tr(`prayer.${next.name}`), tr('m.prayerNow', { city: p.city }), undefined, undefined, { kind: 'extras' })
      if (p.pauseMusic && extras.state.media?.playing) void extras.act({ do: 'media', action: 'pause' })
      setTimeout(() => schedulePrayer(), 60_000) // the one after it
    }, Math.min(Math.max(0, next.at - Date.now()), 86_400_000))
    prayerTimer.unref?.()
  }
  schedulePrayer()
  // water and stand-up reminders: a look each minute (not while resting: away, a game, tucked)
  let wellness = freshWellness(Date.now())
  const wellnessTick = () => {
    const c = store.settings.wellness
    if ((!c.water && !c.stand) || rest === 'deep' || rest === 'off') return
    const r = wellnessCheck(wellness, Date.now(), powerMonitor.getSystemIdleTime(), c)
    wellness = r.st
    if (extras.state.glasses !== wellness.glasses) { extras.state.glasses = wellness.glasses; push() }
    if (r.due) { send(CH.notice, { kind: 'wellness', what: r.due }); bringBack() }
  }
  wellnessAnswerHandler = (what, done) => {
    wellness = wellnessAnswer(wellness, what, done, Date.now(), store.settings.wellness)
    extras.state.glasses = wellness.glasses
    push()
  }
  // screen time: the app in front, counted while you are here (local only; today's is kept in screentime.json)
  const screenFile = path.join(userData, 'screentime.json')
  let screenDay: ScreenDay = freshScreen(Date.now())
  try { const j = JSON.parse(fs.readFileSync(screenFile, 'utf8')) as ScreenDay; if (j.day === screenDay.day && j.apps) screenDay = j } catch { /* none yet */ }
  let savedScreen = screenDay // countTime returns the same day object when nothing was counted
  const front = { app: '', since: Date.now() }
  // not while tucked or away: the foreground watch is off then (other watchers may still see windows go by)
  let counting = false
  const creditFront = () => {
    const now = Date.now()
    // no input for 5 minutes: you are away; and a gap longer than the minute's look (sleep, switched off) is not app time
    const seconds = (now - front.since) / 1000
    if (powerMonitor.getSystemIdleTime() < 300 && seconds <= 90) screenDay = countTime(screenDay, front.app, seconds, now)
    front.since = now
  }
  native.on('foreground', (w: { process?: string } | null) => {
    if (!counting) return
    const app = appName(w?.process ?? '')
    if (app !== front.app) { creditFront(); front.app = app }
  })
  const showScreen = () => {
    const top = store.settings.screenTime.enabled ? topApps(screenDay) : []
    if (JSON.stringify(top) !== JSON.stringify(extras.state.screen)) { extras.state.screen = top; push() }
  }
  const screenTick = () => {
    if (!counting) return
    creditFront()
    showScreen()
    if (screenDay === savedScreen) return
    savedScreen = screenDay
    try { writeJsonAtomic(screenFile, screenDay) } catch (err) { log.warn('screen time:', (err as Error).message) }
  }
  setInterval(() => { wellnessTick(); screenTick() }, 60_000).unref()
  applyScreen = () => {
    if (counting) creditFront()
    front.since = Date.now()
    counting = store.settings.screenTime.enabled && rest !== 'off' && !sleepy
    native.watch('foreground', counting, 'screentime')
    showScreen()
  }
  applyScreen()
  // the Windows drive almost full: a peek and a notification, at most once a day (not while resting)
  let diskTold = ''
  const checkDisk = async () => {
    if (rest === 'deep' || rest === 'off') return
    const drive = (process.env.SystemDrive ?? 'C:') + '\\'
    const st = await fs.promises.statfs(drive).catch(() => null)
    if (!st) return
    const free = st.bavail * st.bsize, total = st.blocks * st.bsize, today = new Date().toDateString()
    if (!diskLow(free, total) || diskTold === today) return
    diskTold = today
    const gb = (free / 1e9).toFixed(1)
    send(CH.notice, { kind: 'disk', drive: drive.slice(0, 2), free })
    toast(tr('m.diskLow', { drive: drive.slice(0, 2) }), tr('m.diskLowBody', { gb }), undefined, undefined, { kind: 'extras' })
  }
  setTimeout(() => void checkDisk(), 60_000).unref()
  setInterval(() => void checkDisk(), 30 * 60_000).unref()
  // Claude's plan usage from Anthropic every 5 minutes (also the Claude app's sessions, which run no status line)
  const planUsage = async () => {
    if (!store.settings.agents.claude.enabled || !store.settings.agents.claude.planUsage || rest === 'deep' || rest === 'off') return
    const r = await fetchPlanUsage()
    if ('usage' in r) hub.setUsage('claude', { ...r.usage, note: undefined })
    else if (r.problem === 'expired' && !hub.usage.claude?.fiveHour) hub.setUsage('claude', { note: 'expired' })
  }
  setTimeout(() => void planUsage(), 5_000).unref()
  setInterval(() => void planUsage(), 5 * 60_000).unref()
  // Codex's plan usage, from its newest session file
  let codexUsage = ''
  setInterval(() => {
    if (!store.settings.agents.codex.enabled || rest === 'deep' || rest === 'off') return
    const u = readCodexUsage(), key = JSON.stringify(u)
    if (u && key !== codexUsage) { codexUsage = key; hub.setUsage('codex', u) }
  }, 30_000).unref()
  // an agent's process (relay hook, OpenCode plugin): find its window once, for "jump to terminal"
  hub.on('pid', (id: string, pid: number) => {
    const s = hub.sessions.get(id)
    if (s?.windowPid || !native.available) return
    native.request<Record<string, unknown>>('window.ofProcess', { pid }).then(w => hub.attachWindow(id, w)).catch(() => {})
  })
  hub.on('question', (id: string) => {
    const seen = islandSeen()
    // in a full-screen game: only the thin line peeks (point at it to answer); otherwise the island switches to its ask size
    if (inGame() && !shownAnyway) { peeking = true; updateVisibility(); send(CH.peek, true) }
    else bringBack()
    // the island already shows it: a Windows notification only if it is still unanswered after 20 s
    const notify = () => {
      const s = hub.sessions.get(id)
      if (s?.ask) toast(tr('m.needsYou', { agent: agentName(s), project: s.project }), s.ask.kind === 'plan' ? tr('m.planReady') : s.detail, id, undefined, { kind: 'asks' })
    }
    if (seen) setTimeout(notify, 20_000).unref()
    else notify()
  })
  hub.on('usage', (agent: Agent, prev: Usage | undefined, next: Usage) => { today.usage(agent, next); usageAlert(agent, prev, next); waitForReset(agent, next) })
  onBattery = powerMonitor.isOnBatteryPower()
  powerMonitor.on('resume', () => schedulePrayer())
  powerMonitor.on('on-battery', () => { onBattery = true; applyRest(); applyAwake() })
  powerMonitor.on('on-ac', () => { onBattery = false; applyRest(); applyAwake() })
  hub.on('cost', (agent: Agent, session: string, total: number) => today.cost(agent, session, total))
  hub.on('finished', (s: Session) => {
    history.add(s)
    if (s.agent !== 'cli' && s.prompt) {
      const seconds = s.startedAt ? Math.round((Date.now() - s.startedAt) / 1000) : 0
      today.task({ agent: s.agent, seconds, files: s.files.length })
      for (const id of pip.finish(seconds)) {
        toast(tr('m.earned', { name: store.settings.pip.name }), translateOr(store.settings.general.language, `o.${id}`, ACHIEVEMENTS.find(a => a.id === id)?.name ?? id), undefined, undefined, { kind: 'extras' })
      }
      refreshTray()
    }
    toastDone(s)
  })
  hub.on('notify', (n: { id: string; title: string; body: string }) => toast(n.title, n.body, n.id, undefined, { kind: 'done' }))
  fullscreen.on('change', (id: number | null) => {
    if (id === null) shownAnyway = false
    log.info(id === null ? 'nothing full screen' : `full screen on display ${id}`)
    updateVisibility()
    applyRest()
  })
  let voice = store.settings.chat.voice, minSeconds = store.settings.terminals.minSeconds
  store.on('change', () => {
    if (spoken() !== store.settings.general.language) { speak(store.settings.general.language); void connectors.retell() }
    applySettings(); refreshTray(); schedulePrayer(); applyScreen(); push()
    if (store.settings.terminals.minSeconds !== minSeconds) { minSeconds = store.settings.terminals.minSeconds; refreshTerminals() }
    // you just chose them: they download (a failed download is retried when you choose them again, not at every change)
    if (store.settings.chat.voice !== voice && store.settings.chat.voice === 'natural' && (voices.state === 'missing' || voices.state === 'failed')) void voices.install()
    voice = store.settings.chat.voice
  })
  updater.on('change', (s: { state: string; version?: string }) => {
    refreshTray()
    if (s.state === 'ready') toast(tr('m.updateReady', { version: s.version ?? '' }), tr('m.updateReadyBody'))
  })
  store.watch()
  applySettings()
  refreshTray()
  if (!store.settings.general.welcomed) settingsWin.openWelcome()
  // just updated: Settings opens on What's new (a fresh install has the welcome tour instead). Before 0.4.0 no
  // version was kept, so a Pebble that already said hello counts as updated.
  const versionFile = path.join(userData, 'version.txt')
  let before = ''
  try { before = fs.readFileSync(versionFile, 'utf8').trim() } catch { before = store.settings.general.welcomed ? 'older' : '' }
  if (before !== app.getVersion()) {
    try { fs.writeFileSync(versionFile, app.getVersion()) } catch (err) { log.warn('version:', (err as Error).message) }
    if (before && store.settings.general.welcomed) setTimeout(() => settingsWin.open(false, 'whatsnew'), 3000).unref()
  }
})
