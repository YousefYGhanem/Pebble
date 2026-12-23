import { randomUUID } from 'node:crypto'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { EventEmitter } from 'node:events'
import { app, clipboard, ClipboardItem, nativeImage, screen, shell } from 'electron'
import type { RestLevel } from '../rest'
import { addTodo, batteryAlerts, emptyExtras, focusFinished, MAX_NOTES, MAX_NOTE_TEXT, MAX_TODOS, nextDue, noticesFor, toggleTodo, trimClips, type PcState, type Accessory, type Action, type ExtrasState, type Media, type Note, type ShelfFile, type Todo } from '../../shared/extras'
import type { Settings } from '../../shared/settings'
import type { Native } from '../native'
import { Lyrics } from './lyrics'
import { writeJsonAtomic } from '../store'
import { logger } from '../log'

const log = logger('extras')
const MAX_SHELF = 24, MAX_CLIPS = 25
export { MAX_NOTES, MAX_TODOS }
export const MAX_TIMERS = 10
/** a longer copy is not listed: part of it, pasted back, would look like all of it */
const MAX_CLIP_TEXT = 1_000_000
const IMAGE = /\.(png|jpe?g|gif|webp|bmp)$/i
// password managers mark what they copy like this; Windows' own clipboard history skips it too
const PRIVATE_FORMATS = ['ExcludeClipboardContentFromMonitorProcessing', 'Clipboard Viewer Ignore']
// these two mark it by holding a DWORD 0 (as Windows' history and Native read them)
const NOT_FOR_HISTORY = ['CanIncludeInClipboardHistory', 'CanUploadToCloudClipboard']
const raw = (f: string) => `electron application/osclipboard;format="${f}"`
const isPrivate = async () => {
  for (const f of PRIVATE_FORMATS) if (await clipboard.has(raw(f))) return true
  for (const f of NOT_FOR_HISTORY) {
    if (!await clipboard.has(raw(f))) continue
    try {
      const blob = await (await clipboard.read())[0]?.getType(raw(f))
      const b = blob instanceof Blob ? Buffer.from(await blob.arrayBuffer()) : null
      if (b && b.length >= 4 && b.readUInt32LE(0) === 0) return true
    } catch { /* this Electron can't read the raw format: as before */ }
  }
  return false
}
/** The picture on the clipboard as PNG, or null. */
async function clipboardPng(): Promise<Buffer | null> {
  if (!await clipboard.has('image/png')) return null
  const item = (await clipboard.read()).find(i => i.types.includes('image/png'))
  return item ? Buffer.from(await (await item.getType('image/png')).arrayBuffer()) : null
}

/**
 * The extras' state and what they do (shared/extras.ts). Emits 'change' when the island should redraw,
 * 'peak' (0–1, ~30 a second while music plays) and 'focus-done'.
 */
export class Extras extends EventEmitter {
  state: ExtrasState = emptyExtras()
  private lyrics: Lyrics
  private songKey = ''
  private lastClip = ''
  private clipId = 0
  private cpuPrev = os.cpus()
  private pc: PcState | null = null
  private focusTimer?: NodeJS.Timeout

  constructor(private dir: string, private native: Native, private settings: () => Settings) {
    super()
    this.lyrics = new Lyrics(dir)
    this.state.notes = this.readList<Note>('notes').slice(0, MAX_NOTES)
    this.state.todos = this.readList<Todo>('todos').slice(0, MAX_TODOS)
    this.remind()
    try {
      const v = JSON.parse(fs.readFileSync(this.file('shelf'), 'utf8'))
      // the file lists newest first and each add goes on top: added back oldest first, the order stays
      if (Array.isArray(v)) {
        const files = v.filter(f => typeof f?.path === 'string').reverse()
        void this.addToShelf(files.map(f => f.path), files.map(f => f.addedAt))
      }
    } catch {}
  }

  private file = (name: string) => path.join(this.dir, name + '.json')
  private changed = () => this.emit('change')
  /** A saved list; one that cannot be read is kept aside before anything saves over it. */
  private readList<T>(name: string): T[] {
    const file = this.file(name)
    if (!fs.existsSync(file)) return []
    try { const v = JSON.parse(fs.readFileSync(file, 'utf8')); if (Array.isArray(v)) return v } catch { /* kept aside below */ }
    const aside = this.file(`${name}.broken-${Date.now()}`)
    try { fs.copyFileSync(file, aside); log.warn(`${name}.json could not be read; kept it as ${aside}`) } catch (err) { log.warn(`${name}.json could not be read, nor kept aside:`, (err as Error).message) }
    return []
  }

  start() {
    this.native.on('media', (m: Media | null) => void this.onMedia(m))
    this.native.on('peak', (p: number) => this.emit('peak', p))
    // Windows' volume, also when you change it elsewhere (keyboard keys, the taskbar)
    this.native.on('audio', (a: { volume: number; muted: boolean } & PcState | null) => {
      this.state.volume = a ? { level: a.volume, muted: a.muted } : null
      this.state.mic = a?.mic ?? null
      // what changed on the PC: the island peeks at it (Settings → General → Peeks)
      if (a) { for (const n of noticesFor(this.pc, a)) this.emit('notice', n); this.pc = a }
      // Windows counts each copy: the clipboard is read only when the count moved
      const seq = (a as { clip?: number } | null)?.clip
      if (seq !== undefined && seq !== this.clipSeq) { this.clipSeq = seq; void this.readClipboard() }
      this.changed()
    })
    this.native.on('ready', () => { void this.readRadios(); this.readPower(); void this.readBatteries() })
    // an accessory connected: its battery a few seconds later (it reports once it is settled), then a peek
    this.native.on('accessory', (d: { name?: unknown; kind?: unknown }) => {
      if (typeof d?.name !== 'string' || !d.name) return
      const name = d.name.slice(0, 60), kind = (['mouse', 'keyboard', 'headset', 'controller', 'device'].includes(d.kind as string) ? d.kind : 'device') as Accessory['kind']
      const find = async () => { await this.readBatteries(); return this.state.accessories.find(x => x.name === name) }
      setTimeout(async () => {
        // headphones tell their battery a few seconds after they connect: one more look before the peek goes without it
        const a = (await find()) ?? (await new Promise<Accessory | undefined>(r => setTimeout(() => r(find()), 6000)))
        this.emit('notice', { kind: 'connected', name, device: a?.kind ?? kind, level: a?.level, charging: a?.charging })
      }, 4000)
    })
    this.applySettings()
    // without the native helper (its PC poll tells when the clipboard changed), a check each second
    setInterval(() => { if (!this.native.available) void this.readClipboard() }, 1000).unref()
    setInterval(() => this.sampleSystem(), 3000).unref()
    setInterval(() => void this.readRadios(), 60_000).unref()
    setInterval(() => void this.readBatteries(), 5 * 60_000).unref() // batteries drain slowly
  }

  /** Music on/off from the settings. */
  applySettings() {
    const on = this.settings().music.enabled
    this.native.watch('media', on && this.rest !== 'off') // watching again sends the song playing now
    this.native.watch('audio', !this.deep()) // the volume (music), and the PC's changes the island peeks at
    const batteries = this.settings().features.batteries
    if (batteries !== this.batteriesOn) { this.batteriesOn = batteries; void this.readBatteries() } // switched in Settings
    this.native.watch('accessories', batteries && !this.deep()) // a peek when one connects
    if (!on && this.state.media) { this.state.media = null; this.state.art = null; this.state.lyrics = null; this.songKey = ''; this.changed() }
    const lyrics = on && this.settings().music.lyrics
    if (lyrics !== this.lyricsOn) { // switched during a song
      this.lyricsOn = lyrics
      if (lyrics && this.state.media) this.findLyrics(this.state.media)
      else if (!lyrics && this.state.lyrics) { this.state.lyrics = null; this.changed() }
    }
    this.peaks()
  }

  /** Resting (rest.ts): 'light' stops the PC readings, 'deep' also the clipboard, the volume and the sound wave, 'off' music too. */
  rest: RestLevel = 'awake'
  private deep = () => this.rest === 'deep' || this.rest === 'off'
  setRest(level: RestLevel) {
    if (level === this.rest) return
    this.rest = level
    this.applySettings()
    if (level === 'awake') this.sampleSystem()
  }

  // the sound level only while something plays (the island's wave), and not while resting deeply
  private peaksOn = false
  private peaks() {
    const on = !!this.state.media?.playing && !this.deep()
    if (on !== this.peaksOn) { this.peaksOn = on; this.native.watch('peaks', on) }
  }

  // ---------- music ----------

  private lyricsOn = false
  private findLyrics(m: Media) {
    const key = this.songKey
    this.lyrics.get(m).then(lines => { if (this.songKey === key && this.settings().music.lyrics) { this.state.lyrics = lines; this.changed() } }).catch(() => {})
  }

  private async onMedia(m: Media | null) {
    if (!this.settings().music.enabled) return
    const wasPlaying = !!this.state.media?.playing
    this.state.media = m && (m.title || m.artist) ? m : null
    const key = m ? `${m.app}\n${m.artist}\n${m.title}` : ''
    if (key !== this.songKey) {
      this.songKey = key
      this.state.art = null
      this.state.lyrics = null
      if (m) {
        this.native.request<string | null>('media.art').then(art => { if (this.songKey === key) { this.state.art = art; this.changed() } }).catch(() => {})
        if (this.settings().music.lyrics) this.findLyrics(m)
      }
    }
    if (!!this.state.media?.playing !== wasPlaying) this.peaks()
    this.changed()
  }

  // ---------- the file shelf ----------

  private async addToShelf(paths: string[], addedAt: number[] = []) {
    for (const [i, p] of paths.entries()) {
      if (this.state.shelf.some(f => f.path === p)) continue
      let st: fs.Stats
      try { st = fs.statSync(p) } catch { continue }
      if (!st.isFile()) continue
      let icon = ''
      try {
        icon = IMAGE.test(p)
          ? (await nativeImage.createThumbnailFromPath(p, { width: 120, height: 120 })).toDataURL()
          : (await app.getFileIcon(p, { size: 'large' })).toDataURL()
      } catch {}
      this.state.shelf = [{ path: p, name: path.basename(p), icon, size: st.size, addedAt: addedAt[i] ?? Date.now() } satisfies ShelfFile, ...this.state.shelf].slice(0, MAX_SHELF)
    }
    this.saveShelf()
  }

  private saveShelf() {
    try { writeJsonAtomic(this.file('shelf'), this.state.shelf.map(f => ({ path: f.path, addedAt: f.addedAt }))) } catch {}
    this.changed()
  }

  /** Adds a file (also from the phone drop). */
  shelve(paths: string[]) { return this.addToShelf(paths) }

  // ---------- clipboard: kept in memory only, never written to disk ----------

  private reading = false
  private clipSeq = -1
  /** copied pictures, by clip id (memory only; the state carries a small preview) */
  private images = new Map<number, Electron.NativeImage>()
  private lastImage = ''
  /** when you asked for a snip: the next picture copied within a minute is it */
  private snipping = 0
  private ratesDay = ''
  private timerHandles = new Map<string, NodeJS.Timeout>()
  private snipSeq = -1
  private async readClipboard() {
    if (this.snipping && Date.now() - this.snipping < 60_000 && (this.clipSeq !== this.snipSeq || !this.native.available)) {
      const at = this.snipping
      this.snipping = 0 // before any await: a second clipboard event for the same snip is not a second snip
      if (await this.takeSnip()) return
      this.snipping = at
    }
    if (!this.settings().clipboard.enabled) { if (this.state.clipboard.length) { this.state.clipboard = []; this.changed() } return }
    if (this.reading || this.deep()) return // away or in a game: nothing new gets copied
    this.reading = true
    let text = '', picture: Electron.NativeImage | null = null
    try {
      text = await clipboard.readText()
      const png = text.trim() ? null : await clipboardPng()
      if (png) picture = nativeImage.createFromBuffer(png)
      else {
        if (text === this.lastClip) return // nothing new (the format checks only for new text)
        this.lastClip = text
      }
      if (await isPrivate()) return
    } catch { return } finally { this.reading = false }
    if (picture && !picture.isEmpty()) { this.lastClip = ''; return this.addPicture(picture) }
    this.addText(text)
  }

  /** Copied text goes on top; the same text again moves up and keeps its pin. */
  private addText(text: string) {
    if (!text.trim() || text.length > MAX_CLIP_TEXT) return
    const old = this.state.clipboard.find(c => !c.image && c.text === text)
    this.state.clipboard = trimClips([{ ...(old ?? { id: ++this.clipId, text }), at: Date.now() }, ...this.state.clipboard.filter(c => c !== old)], MAX_CLIPS)
    this.changed()
  }

  /** You took something off the list: copied again, it is new. Without the helper the clipboard is read each second, and what is still on it would come right back. */
  private forgetLast() { if (this.native.available) this.lastClip = this.lastImage = '' }

  /** Windows' snipping overlay put your snip on the clipboard: it goes to the shelf as a PNG (Pictures, Pebble folder), and the
   * text OCR reads on it into the clipboard list. */
  private async takeSnip(): Promise<boolean> {
    let png: Buffer | null
    try { png = await clipboardPng() } catch { return false }
    if (!png) return false
    const d = new Date(), two = (n: number) => String(n).padStart(2, '0')
    const stamp = `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())} ${two(d.getHours())}.${two(d.getMinutes())}.${two(d.getSeconds())}`
    const file = path.join(app.getPath('pictures'), 'Pebble', `Snip ${stamp}.png`)
    try { fs.mkdirSync(path.dirname(file), { recursive: true }); fs.writeFileSync(file, png) } catch { return false }
    await this.addToShelf([file])
    const text = (await this.native.request<string>('ocr.file', { file }).catch(() => '')).trim()
    if (this.settings().clipboard.enabled) this.addText(text)
    return true
  }

  /** A copied picture: a small preview in the list, the picture itself kept here (the newest 8). */
  private addPicture(img: Electron.NativeImage) {
    const { width, height } = img.getSize()
    const small = img.resize({ width: Math.min(160, width), quality: 'good' })
    const preview = `data:image/jpeg;base64,${small.toJPEG(72).toString('base64')}`
    if (preview === this.lastImage) return // the same picture again (copied back from the list)
    this.lastImage = preview
    const id = ++this.clipId
    this.images.set(id, img)
    let list = trimClips([{ id, text: '', image: preview, size: `${width}×${height}`, at: Date.now() }, ...this.state.clipboard], MAX_CLIPS)
    // pictures are big: the newest 8 (pinned ones stay)
    const pictures = list.filter(c => c.image && !c.pinned)
    for (const old of pictures.slice(8)) list = list.filter(c => c.id !== old.id)
    for (const key of [...this.images.keys()]) if (!list.some(c => c.id === key)) this.images.delete(key)
    this.state.clipboard = list
    this.changed()
  }

  // ---------- PC ----------

  /** the game strip shows the PC's readings, so they go on during a game */
  setStrip(on: boolean) {
    if (on === this.state.strip) return
    this.state.strip = on
    if (on) this.sampleSystem()
    this.changed()
  }
  /** Windows' power mode, read again when Home asks (it can change elsewhere) */
  readPower() { this.native.request<string | null>('power.get').then(p => { if (p !== this.state.power) { this.state.power = p as ExtrasState['power']; this.changed() } }).catch(() => {}) }

  private sampleSystem() {
    if (this.rest !== 'awake' && !this.state.strip) return
    const now = os.cpus()
    let busy = 0, total = 0
    now.forEach((c, i) => {
      const p = this.cpuPrev[i]?.times, t = c.times
      if (!p) return
      const d = (k: keyof typeof t) => t[k] - p[k]
      const all = d('user') + d('nice') + d('sys') + d('idle') + d('irq')
      busy += all - d('idle'); total += all
    })
    this.cpuPrev = now
    const cpu = total ? Math.round((busy / total) * 100) : 0
    const ram = Math.round((1 - os.freemem() / os.totalmem()) * 100)
    if (Math.abs(cpu - this.state.system.cpu) >= 5 || Math.abs(ram - this.state.system.ram) >= 1) { this.state.system = { ...this.state.system, cpu, ram }; this.changed() }
    // over a game: the GPU and temperatures too, only for the items you show
    const items = this.settings().strip.items
    if (this.state.strip && this.native.available && items.some(i => i === 'gpu' || i === 'gpuTemp' || i === 'cpuTemp')) {
      this.native.request<{ gpu: number | null; gpuTemp: number | null; cpuTemp: number | null }>('sensors.read').then(r => {
        const s = this.state.system
        if (r.gpu !== s.gpu || r.gpuTemp !== s.gpuTemp || r.cpuTemp !== s.cpuTemp) { this.state.system = { ...s, ...r }; this.changed() }
      }).catch(() => {})
    }
  }

  private batteryTold = new Map<string, number>()
  private batteriesOn?: boolean
  /** Wireless accessories' batteries (native/Accessories.cs); a peek when one runs low. Not while away or in a game. */
  async readBatteries() {
    if (!this.native.available || this.deep()) return
    if (!this.settings().features.batteries) { if (this.state.accessories.length) { this.state.accessories = []; this.changed() } return }
    try {
      const KINDS = ['mouse', 'keyboard', 'headset', 'controller', 'device']
      const list = (await this.native.request<Accessory[]>('batteries.read'))
        .filter(a => typeof a.name === 'string' && Number.isInteger(a.level) && a.level >= 1 && a.level <= 100 && KINDS.includes(a.kind))
        .map(a => ({ ...a, name: a.name.slice(0, 60) }))
        .sort((a, b) => a.level - b.level)
      for (const { a, critical } of batteryAlerts(list, this.batteryTold)) this.emit('notice', { kind: 'battery', name: a.name, device: a.kind, level: a.level, critical })
      if (JSON.stringify(list) !== JSON.stringify(this.state.accessories)) { this.state.accessories = list; this.changed() }
    } catch (err) { log.warn('batteries:', (err as Error).message) }
  }

  private async readRadios() {
    if (!this.native.available || this.deep()) return
    try {
      const list = await this.native.request<{ kind: string; on: boolean }[]>('radios.get')
      const r = { wifi: list.find(x => x.kind === 'wifi')?.on, bluetooth: list.find(x => x.kind === 'bluetooth')?.on }
      if (JSON.stringify(r) !== JSON.stringify(this.state.radios)) { this.state.radios = r; this.changed() }
    } catch (err) { log.warn('radios:', (err as Error).message) }
  }

  // ---------- tasks: one timer, for the next task with a time ----------

  private todoTimer?: NodeJS.Timeout
  private saveTodos() {
    try { writeJsonAtomic(this.file('todos'), this.state.todos) } catch {}
    this.remind()
    this.changed()
  }
  /** Sets the timer for the next due task; when it fires, the island shows it (Done / Snooze) and Windows notifies. */
  private remind() {
    clearTimeout(this.todoTimer)
    const t = nextDue(this.state.todos)
    if (!t?.due) return
    // timers longer than about 24 days overflow: wake up a day before and look again
    this.todoTimer = setTimeout(() => {
      if (t.due! > Date.now() + 1000) return this.remind()
      this.emit('notice', { kind: 'todo', id: t.id, text: t.text })
      // fired once: it comes back only if snoozed (or its next day, if it repeats)
      this.state.todos = this.state.todos.map(x => (x.id === t.id ? { ...x, due: x.daily ? toggleTodo({ ...x, done: false }, Date.now()).due : undefined } : x))
      this.saveTodos()
    }, Math.min(Math.max(0, t.due - Date.now()), 86_400_000))
    this.todoTimer.unref?.()
  }

  // ---------- focus timer ----------

  private schedule() {
    clearTimeout(this.focusTimer)
    const f = this.state.focus
    if (!f?.endsAt) return
    this.focusTimer = setTimeout(() => {
      this.state.focus = null
      this.state.focusDone = focusFinished(this.state.focusDone, f, Date.now())
      this.emit('focus-done', f.seconds, !!f.break)
      this.changed()
    }, Math.max(0, f.endsAt - Date.now()))
  }

  // ---------- actions from the island ----------

  async act(a: Action) {
    const s = this.state
    switch (a.do) {
      case 'media': return this.native.request('media.control', { action: a.action, positionMs: a.positionMs ?? 0 })
      case 'quick.copy': this.lastClip = a.text; clipboard.writeText(a.text); return
      case 'timer.start': {
        if (s.timers.length >= MAX_TIMERS) return
        const t = { id: randomUUID(), name: a.name.trim(), endsAt: Date.now() + Math.round(a.seconds) * 1000 }
        this.timerHandles.set(t.id, setTimeout(() => {
          this.timerHandles.delete(t.id)
          s.timers = s.timers.filter(x => x.id !== t.id)
          this.emit('notice', { kind: 'timer', text: t.name })
          this.changed()
        }, t.endsAt - Date.now()))
        s.timers = [...s.timers, t].sort((x, y) => x.endsAt - y.endsAt)
        return this.changed()
      }
      case 'timer.stop': clearTimeout(this.timerHandles.get(a.id)); this.timerHandles.delete(a.id); s.timers = s.timers.filter(x => x.id !== a.id); return this.changed()
      case 'quick.clip': {
        // what the clipboard tools work on; a copy password managers mark private stays out, as in the history
        let text = ''
        try {
          text = (await clipboard.readText()).slice(0, 100_000)
          if (await isPrivate()) text = ''
        } catch { text = '' }
        if (text !== s.clipText) { s.clipText = text; this.changed() }
        return
      }
      case 'quick.pick': {
        // the pixel under the mouse, in real pixels, read with the helper's screen capture
        const at = screen.dipToScreenPoint(screen.getCursorScreenPoint())
        const file = path.join(os.tmpdir(), `pebble-pick-${process.pid}.png`)
        try {
          await this.native.request('screen.capture', { x: Math.round(at.x), y: Math.round(at.y), w: 1, h: 1, file })
          const px = nativeImage.createFromPath(file).toBitmap() // BGRA
          if (px.length < 3) return
          s.picked = { hex: '#' + [px[2]!, px[1]!, px[0]!].map(v => v.toString(16).padStart(2, '0')).join(''), at: Date.now() }
          this.changed()
        } catch { /* no helper: nothing to read */ } finally { fs.rm(file, { force: true }, () => {}) }
        return
      }
      case 'quick.rates': {
        // the European Central Bank's daily rates (Frankfurter: free, no key), once a day
        if (s.rates && this.ratesDay === new Date().toDateString()) return
        const r = await fetch('https://api.frankfurter.dev/v1/latest', { signal: AbortSignal.timeout(10_000) }).then(x => x.json() as Promise<{ rates?: Record<string, number> }>).catch(() => null)
        if (!r?.rates) return
        s.rates = { EUR: 1, ...r.rates }
        this.ratesDay = new Date().toDateString()
        return this.changed()
      }
      case 'mixer.refresh': case 'mixer.set': {
        const list = await this.native.request<ExtrasState['mixer']>(a.do === 'mixer.refresh' ? 'mixer.list' : 'mixer.set',
          a.do === 'mixer.set' ? { name: a.name, ...(a.volume !== undefined ? { volume: Math.round(a.volume) } : {}), ...(a.muted !== undefined ? { muted: a.muted } : {}) } : {}).catch(() => null)
        if (JSON.stringify(list) !== JSON.stringify(s.mixer)) { s.mixer = list; this.changed() }
        return
      }
      case 'volume': return this.native.request('audio.set', { ...(a.volume !== undefined ? { volume: Math.round(a.volume) } : {}), ...(a.muted !== undefined ? { muted: a.muted } : {}) })
      case 'shelf.add': return this.addToShelf(a.paths)
      case 'shelf.open': if (s.shelf.some(f => f.path === a.path)) await shell.openPath(a.path); return
      case 'shelf.reveal': if (s.shelf.some(f => f.path === a.path)) shell.showItemInFolder(a.path); return
      case 'shelf.remove': s.shelf = s.shelf.filter(f => f.path !== a.path); return this.saveShelf()
      case 'shelf.clear': s.shelf = []; return this.saveShelf()
      case 'snip': this.snipping = Date.now(); this.snipSeq = this.clipSeq; await shell.openExternal('ms-screenclip:'); return
      case 'clip.copy': {
        const c = s.clipboard.find(x => x.id === a.id)
        const img = c?.image ? this.images.get(c.id) : undefined
        if (img) { this.lastImage = c!.image!; await clipboard.write([new ClipboardItem({ 'image/png': new Blob([new Uint8Array(img.toPNG())], { type: 'image/png' }) })]) }
        else if (c) { this.lastClip = c.text; await clipboard.writeText(c.text) }
        return
      }
      case 'clip.clear': s.clipboard = s.clipboard.filter(c => c.pinned); this.forgetLast(); return this.changed() // pinned ones stay
      case 'clip.pin': s.clipboard = trimClips(s.clipboard.map(c => (c.id === a.id ? { ...c, pinned: !c.pinned } : c)), MAX_CLIPS); return this.changed()
      case 'clip.remove': s.clipboard = s.clipboard.filter(c => c.id !== a.id); this.forgetLast(); return this.changed()
      case 'todo.add': s.todos = addTodo(s.todos, { id: randomUUID(), text: a.text.trim().slice(0, 300), at: Date.now(), done: false, due: a.due, daily: a.daily || undefined }, MAX_TODOS) ?? s.todos; return this.saveTodos()
      case 'todo.done': if (s.todos.some(t => t.id === a.id && t.done)) return // ticked in the list already
      // falls through
      case 'todo.toggle': s.todos = s.todos.map(t => (t.id === a.id ? toggleTodo(t, Date.now()) : t)); return this.saveTodos()
      case 'todo.remove': s.todos = s.todos.filter(t => t.id !== a.id); return this.saveTodos()
      case 'todo.snooze': s.todos = s.todos.map(t => (t.id === a.id ? { ...t, due: Date.now() + a.minutes * 60_000 } : t)); return this.saveTodos()
      case 'notes.save':
        s.notes = a.notes.slice(0, MAX_NOTES)
        try { writeJsonAtomic(this.file('notes'), s.notes) } catch {}
        return this.changed()
      case 'focus.start': s.focus = { seconds: a.seconds, endsAt: Date.now() + a.seconds * 1000, break: a.break || undefined }; this.schedule(); return this.changed()
      case 'focus.pause':
        if (s.focus?.endsAt) { s.focus = { seconds: s.focus.seconds, left: Math.max(0, Math.round((s.focus.endsAt - Date.now()) / 1000)), break: s.focus.break }; this.schedule() }
        return this.changed()
      case 'focus.resume':
        if (s.focus?.left !== undefined) { s.focus = { seconds: s.focus.seconds, endsAt: Date.now() + s.focus.left * 1000, break: s.focus.break }; this.schedule() }
        return this.changed()
      case 'focus.stop': s.focus = null; this.schedule(); return this.changed()
      case 'radio':
        if (!(await this.native.request<boolean>('radios.set', { kind: a.kind, on: a.on }))) {
          // Windows did not let Pebble switch it: open Windows' own switches
          void shell.openExternal(a.kind === 'wifi' ? 'ms-settings:network-wifi' : 'ms-settings:bluetooth')
        }
        return this.readRadios()
      case 'open': return shell.openExternal(a.what === 'wifi' ? 'ms-availablenetworks:' : 'ms-settings:bluetooth')
      default: return // drop.* and shelf.drag are handled in index.ts (they need the window)
    }
  }
}

/** Only well-formed actions from the island reach the extras. */
export function validAction(a: unknown): a is Action {
  const o = a as Record<string, unknown>
  if (!o || typeof o !== 'object' || typeof o.do !== 'string') return false
  const str = (v: unknown) => typeof v === 'string' && v.length > 0 && v.length < 4096
  switch (o.do) {
    case 'media': return ['toggle', 'pause', 'next', 'previous', 'seek'].includes(o.action as string) && (o.positionMs === undefined || (typeof o.positionMs === 'number' && o.positionMs >= 0))
    case 'volume': return (o.volume === undefined || (typeof o.volume === 'number' && o.volume >= 0 && o.volume <= 100)) && (o.muted === undefined || typeof o.muted === 'boolean') && (o.volume !== undefined || o.muted !== undefined)
    case 'shelf.add': return Array.isArray(o.paths) && o.paths.length <= 50 && o.paths.every(str)
    case 'shelf.open': case 'shelf.reveal': case 'shelf.remove': case 'shelf.drag': return str(o.path)
    case 'clip.copy': case 'clip.remove': case 'clip.pin': return Number.isInteger(o.id)
    case 'mixer.refresh': case 'quick.rates': case 'quick.clip': case 'quick.pick': return true
    case 'quick.copy': return typeof o.text === 'string' && o.text.length <= 2_000_000 // a tool's result for up to 100,000 copied characters
    case 'timer.start': return Number.isFinite(o.seconds) && (o.seconds as number) >= 1 && (o.seconds as number) <= 7 * 86400 && typeof o.name === 'string' && o.name.length <= 60
    case 'timer.stop': return typeof o.id === 'string' && o.id.length <= 64
    case 'quick.translate': return typeof o.text === 'string' && !!o.text.trim() && o.text.length <= 2000 && typeof o.to === 'string' && /^[a-z]{2}$/.test(o.to)
    case 'mixer.set': return typeof o.name === 'string' && o.name.length <= 100
      && (o.volume === undefined || (typeof o.volume === 'number' && o.volume >= 0 && o.volume <= 100)) && (o.muted === undefined || typeof o.muted === 'boolean')
    case 'wellness': return (o.what === 'water' || o.what === 'stand') && typeof o.done === 'boolean'
    case 'update.install': case 'mic.toggle': return true
    case 'power': return ['efficiency', 'balanced', 'performance'].includes(o.mode as string)
    case 'focus.sound': return ['off', 'rain', 'deep', 'waves'].includes(o.sound as string)
    case 'tip.seen': return o.id === 'ask' || o.id === 'tuck' || o.id === 'drop'
    case 'todo.add': return typeof o.text === 'string' && !!o.text.trim() && o.text.length <= 300
      && (o.due === undefined || (typeof o.due === 'number' && o.due > 0)) && (o.daily === undefined || typeof o.daily === 'boolean')
    case 'todo.toggle': case 'todo.done': case 'todo.remove': return typeof o.id === 'string' && o.id.length <= 64
    case 'todo.snooze': return typeof o.id === 'string' && o.id.length <= 64 && Number.isInteger(o.minutes) && (o.minutes as number) >= 1 && (o.minutes as number) <= 24 * 60
    case 'notes.save': return Array.isArray(o.notes) && o.notes.length <= MAX_NOTES
      && o.notes.every((n: Note) => n && typeof n.id === 'string' && typeof n.text === 'string' && n.text.length <= MAX_NOTE_TEXT && typeof n.at === 'number')
    case 'settings.open': return o.tab === undefined || o.tab === 'connectors'
    case 'focus.start': return Number.isInteger(o.seconds) && (o.seconds as number) >= 1 && (o.seconds as number) <= 24 * 3600 && (o.break === undefined || typeof o.break === 'boolean')
    case 'radio': return (o.kind === 'wifi' || o.kind === 'bluetooth') && typeof o.on === 'boolean'
    case 'open': return o.what === 'wifi' || o.what === 'bluetooth'
    case 'shelf.clear': case 'snip': case 'clip.clear': case 'focus.pause': case 'focus.resume': case 'focus.stop': case 'drop.start': case 'drop.stop': case 'drop.allow': case 'drop.network': case 'chat.stop': case 'chat.clear': case 'chat.signIn': case 'chat.windows': case 'chat.dictate': return true
    case 'chat.look': return Number.isSafeInteger(o.hwnd)
    case 'chat.undo': return typeof o.id === 'string' && o.id.length <= 64
    case 'chat.answer': return typeof o.id === 'string' && o.id.length <= 64 && typeof o.yes === 'boolean'
    case 'chat.say': return o.at === null || Number.isFinite(o.at)
    case 'word.check': case 'word.close': return true
    case 'word.apply': return Array.isArray(o.picks) && o.picks.length <= 25 && o.picks.every(Number.isInteger)
    case 'chat.send': return typeof o.text === 'string' && o.text.length <= 20000
    case 'widget.open': return str(o.plugin) && str(o.id) && (o.row === undefined || str(o.row))
    case 'widget.act': return str(o.plugin) && str(o.id) && str(o.row) && str(o.button)
    case 'awake': return typeof o.on === 'boolean'
    default: return false
  }
}
