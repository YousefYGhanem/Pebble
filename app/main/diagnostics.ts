import { execFile } from 'node:child_process'
import os from 'node:os'
import { checkReach } from './extras/reach'

/** name and detail stay English for the copied report; the keys show them in your language in Settings */
export interface Check { name: string; ok: boolean; detail?: string; nameKey?: string; detailKey?: string; vars?: Record<string, string | number> }

export interface DiagnosticsInput {
  version: string
  port: number
  nativeExe: string
  agents: { name: string; available: boolean; connected: boolean }[]
  connectors: { name: string; enabled: boolean; running: boolean; problem?: string }[]
  chat: { provider: string; ready: boolean }
  /** when the browser extension last reported (0: never) */
  extensionSeen: number
  /** CLIs the chat can use: is the command on PATH? */
  cli: string[]
}

const run = (file: string, args: string[], timeout = 20000) => new Promise<{ code: number; out: string }>(resolve =>
  execFile(file, args, { timeout, windowsHide: true }, (err, out) => resolve({ code: err ? (typeof err.code === 'number' ? err.code : 1) : 0, out: String(out) })))

/** Settings → Advanced → Diagnostics: every part of Pebble, checked on this PC. Changes nothing, sends nothing. */
export async function diagnose(i: DiagnosticsInput): Promise<Check[]> {
  const checks: Check[] = [{ name: `Pebble ${i.version}`, ok: true, detail: `Electron ${process.versions.electron}, Windows ${os.release()}` }]

  // the agents' server: answers 403 to a request without the token
  const server = await fetch(`http://127.0.0.1:${i.port}/`, { signal: AbortSignal.timeout(3000) }).then(r => r.status).catch(() => 0)
  checks.push({ name: 'Agent server', ok: server === 403, detail: server ? `port ${i.port}` : `nothing answers on port ${i.port}`,
    nameKey: 'diag.c.server', detailKey: server ? 'diag.d.port' : 'diag.d.noPort', vars: { port: i.port } })

  // phone drop: a Public network or no firewall rule blocks the phone
  const reach = await checkReach(process.execPath).catch(() => null)
  if (reach) checks.push({ name: 'Phone drop', ok: reach.profile !== 'Public' && reach.allowed,
    detail: reach.profile === 'Public' ? 'this network is set to Public: Windows blocks phones' : reach.allowed ? `network ${reach.profile}, firewall allows Pebble` : 'no firewall rule lets Pebble in (Files → Phone offers to add one)',
    nameKey: 'diag.c.drop', detailKey: reach.profile === 'Public' ? 'diag.d.public' : reach.allowed ? 'diag.d.allowed' : 'diag.d.noRule', vars: { profile: reach.profile } })

  const self = await run(i.nativeExe, ['selftest'])
  try {
    const r = JSON.parse(self.out) as { checks: Check[] }
    for (const c of r.checks) checks.push({ name: `Native: ${c.name}`, ok: c.ok, detail: c.detail })
  } catch { checks.push({ name: 'Native helper', ok: false, detail: self.out.trim().slice(0, 200) || `not found: ${i.nativeExe}`, nameKey: 'diag.c.helper' }) }

  for (const a of i.agents) if (a.available || a.connected) checks.push({ name: a.name, ok: a.connected, detail: a.connected ? 'connected' : 'found, not connected', detailKey: a.connected ? 'diag.d.connected' : 'diag.d.notConnected' })
  for (const c of i.connectors) if (c.enabled) checks.push({ name: `Connector: ${c.name}`, ok: c.running && !c.problem, detail: c.problem ?? (c.running ? 'running' : 'stopped'),
    nameKey: 'diag.c.connector', detailKey: c.problem ? undefined : c.running ? 'diag.d.running' : 'diag.d.stopped', vars: { name: c.name } })

  checks.push({ name: `Chat: ${i.chat.provider}`, ok: i.chat.ready, detail: i.chat.ready ? undefined : 'needs a key (Settings → Pip\'s chat)',
    nameKey: 'diag.c.chat', detailKey: i.chat.ready ? undefined : 'diag.d.needsKey', vars: { provider: i.chat.provider } })
  for (const cmd of i.cli) {
    const where = await run('where.exe', [cmd], 5000)
    const found = where.out.trim().split('\n')[0]
    checks.push({ name: `Chat: ${cmd} command`, ok: where.code === 0, detail: found || 'not on PATH', nameKey: 'diag.c.command', detailKey: found ? undefined : 'diag.d.notOnPath', vars: { cmd } })
  }
  const ago = Math.round((Date.now() - i.extensionSeen) / 1000)
  checks.push({ name: 'Browser extension', ok: i.extensionSeen > 0, detail: i.extensionSeen ? `last heard ${ago} s ago` : 'not paired, or no chat tab open',
    nameKey: 'diag.c.extension', detailKey: i.extensionSeen ? 'diag.d.heard' : 'diag.d.notPaired', vars: { s: ago } })
  return checks
}

/** The report as text, for pasting into an issue. */
export const report = (checks: Check[]) => checks.map(c => `${c.ok ? '✓' : '✗'} ${c.name}${c.detail ? ` — ${c.detail}` : ''}`).join('\n')
