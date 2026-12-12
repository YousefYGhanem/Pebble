import { EventEmitter } from 'node:events'
import fs from 'node:fs'
import path from 'node:path'
import { app } from 'electron'
import electronUpdater from 'electron-updater'
import { logger } from './log'
import { verifyRelease } from './update-signature'

const log = logger('update')

export type UpdateState =
  | { state: 'off' } // running from source (npm run dev): nothing to update
  | { state: 'idle' | 'checking' | 'latest' }
  | { state: 'downloading'; version: string; percent: number }
  | { state: 'ready'; version: string }
  | { state: 'error'; error: string }

/**
 * Updates from GitHub Releases (electron-builder.yml → publish). Checks a minute after start and every 6 hours, downloads
 * in the background, and installs when you choose "Restart to update" (or the next time Pebble quits).
 * Emits 'change' with the new state.
 */
export class Updater extends EventEmitter {
  // off from source, in a local build (npm run app writes no app-update.yml: only the installer build says where updates
  // come from) and in the Microsoft Store (the Store updates it)
  status: UpdateState = { state: app.isPackaged && !process.windowsStore && fs.existsSync(path.join(process.resourcesPath, 'app-update.yml')) ? 'idle' : 'off' }
  private timer?: NodeJS.Timeout

  constructor(private enabled: () => boolean) {
    super()
    if (this.status.state === 'off') return
    const u = electronUpdater.autoUpdater
    u.logger = { info: (m: unknown) => log.info(String(m)), warn: (m: unknown) => log.warn(String(m)), error: (m: unknown) => log.error(String(m)), debug: () => {} }
    u.autoDownload = true
    // only once the installer's signature is checked (verified())
    u.autoInstallOnAppQuit = false
    u.on('checking-for-update', () => this.set({ state: 'checking' }))
    u.on('update-not-available', () => this.set({ state: 'latest' }))
    u.on('update-available', info => this.set({ state: 'downloading', version: info.version, percent: 0 }))
    u.on('download-progress', p => { if (this.status.state === 'downloading') this.set({ ...this.status, percent: Math.round(p.percent) }) })
    u.on('update-downloaded', info => { void this.verified(info.version, info.downloadedFile) })
    u.on('error', err => this.set({ state: 'error', error: err.message.split('\n')[0]!.slice(0, 200) }))
  }

  /** Ready to install only when the release's .sig2 is our key's signature of this file as this version; else the
   * file goes and nothing is installed (latest.yml's checksum alone is in the same release it checks). */
  private async verified(version: string, file: string) {
    const name = `Pebble-Setup-${version}.exe`
    try {
      const res = await fetch(`https://github.com/YousefYGhanem/Pebble/releases/download/v${version}/${name}.sig2`, { signal: AbortSignal.timeout(30_000) })
      if (!res.ok) throw new Error(`no signature (${res.status})`)
      if (!verifyRelease(await fs.promises.readFile(file), version, await res.text())) throw new Error('the signature does not match')
    } catch (e) {
      log.warn(`update ${version} not installed: ${(e as Error).message}`)
      fs.promises.rm(file, { force: true }).catch(() => {})
      this.set({ state: 'error', error: `Pebble ${version} could not be checked (${(e as Error).message}), so it was not installed.` })
      return
    }
    electronUpdater.autoUpdater.autoInstallOnAppQuit = true
    this.set({ state: 'ready', version })
  }

  private set(s: UpdateState) { this.status = s; this.emit('change', s) }

  /** Starts (or stops) the regular checks, as the settings say. */
  apply() {
    if (this.status.state === 'off') return
    if (this.enabled() && !this.timer) {
      setTimeout(() => this.check(), 60_000).unref()
      this.timer = setInterval(() => this.check(), 6 * 3600_000)
      this.timer.unref()
    }
    if (!this.enabled() && this.timer) { clearInterval(this.timer); this.timer = undefined }
  }

  check() {
    if (this.status.state === 'off' || this.status.state === 'downloading' || this.status.state === 'ready') return
    electronUpdater.autoUpdater.checkForUpdates().catch(err => this.set({ state: 'error', error: (err as Error).message.slice(0, 200) }))
  }

  /** Quits, installs quietly, and starts the new Pebble. */
  install() {
    if (this.status.state === 'ready') electronUpdater.autoUpdater.quitAndInstall(true, true)
  }
}
