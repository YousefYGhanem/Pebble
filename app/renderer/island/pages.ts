import { locale, t } from '../i18n.svelte'
import type { Step } from '../../shared/state'

// The island's pages, in order (the page row and its arrow keys follow this order).
export const PAGES = [
  { id: 'home', icon: 'home' },
  { id: 'agents', icon: 'agents' },
  { id: 'chat', icon: 'chat' },
  { id: 'music', icon: 'music' },
  { id: 'files', icon: 'files' },
  { id: 'clipboard', icon: 'clipboard' },
  { id: 'notes', icon: 'notes' },
  { id: 'focus', icon: 'focus' },
  { id: 'widgets', icon: 'grid' }
] as const

export type Page = (typeof PAGES)[number]['id']

/** a clock time, "14:05", in the app's language */
export const hhmm = (ms: number) => new Date(ms).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' })

/** "3:07" / "1:02:07" */
export function clock(ms: number): string {
  const t = Math.max(0, Math.round(ms / 1000)), h = Math.floor(t / 3600), m = Math.floor((t % 3600) / 60), s = t % 60
  return h ? `${h}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}` : `${m}:${String(s).padStart(2, '0')}`
}

/** "just now", "4 min ago", "2 h ago" */
export function ago(at: number, now: number): string {
  const m = Math.round((now - at) / 60000)
  return m < 1 ? t('i.time.justNow') : m < 60 ? t('i.time.minAgo', { n: m }) : m < 1440 ? t('i.time.hAgo', { n: Math.round(m / 60) }) : new Date(at).toLocaleDateString(locale())
}

/** "read 3 · edited 2 · ran 1" for this turn, in your language. */
export function stepsSummary(steps: Step[]): string {
  return (['read', 'edit', 'run', 'search'] as const).map(k => [k, steps.filter(x => x.kind === k).length] as const)
    .filter(([, n]) => n > 0).map(([k, n]) => t(`i.steps.${k}`, { n })).join(' · ')
}

/** A session's detail line: the fixed phrases the agents' state writes (in English), in your language. */
export function detailText(d: string): string {
  let m: RegExpExecArray | null
  if (d === 'Session started') return t('i.detail.started')
  if (d === 'Done') return t('i.detail.done')
  if (d === 'Stopped with an error') return t('i.detail.error')
  if (d === 'Working') return t('i.detail.working')
  if (d === 'Answering…') return t('i.detail.answering')
  if ((m = /^Done: ([\s\S]*)$/.exec(d))) return t('i.detail.doneWith', { text: m[1]! })
  if ((m = /^Sent: ([\s\S]*)$/.exec(d))) return t('i.detail.sent', { text: m[1]! })
  if ((m = /^(\S+) failed$/.exec(d))) return t('i.detail.failed', { tool: m[1]! })
  if ((m = /^Answered: ([\s\S]*)$/.exec(d))) return t('x.agent.answered', { text: m[1]! })
  const fixed = STATES[d]
  return fixed ? t(fixed) : d
}
const STATES: Record<string, string> = {
  Allowed: 'x.agent.allowed', Denied: 'x.agent.denied',
  'Not signed in: run /login in Claude Code': 'x.agent.signIn', 'A billing problem with your Claude account': 'x.agent.billing', 'Usage limit reached': 'x.agent.limit',
  'Claude refused the request': 'x.agent.refused', "Claude's servers had a problem": 'x.agent.server', 'The answer was too long': 'x.agent.long'
}

/** The album's main colour (average of the cover, kept bright enough to glow on black), as "r, g, b". */
export async function albumColor(dataUrl: string): Promise<string | null> {
  const img = new Image()
  img.src = dataUrl
  try { await img.decode() } catch { return null }
  const c = document.createElement('canvas')
  c.width = c.height = 16
  const ctx = c.getContext('2d')!
  ctx.drawImage(img, 0, 0, 16, 16)
  const d = ctx.getImageData(0, 0, 16, 16).data
  let r = 0, g = 0, b = 0, n = 0
  for (let i = 0; i < d.length; i += 4) {
    const max = Math.max(d[i]!, d[i + 1]!, d[i + 2]!), min = Math.min(d[i]!, d[i + 1]!, d[i + 2]!)
    const w = 1 + (max - min) / 32 // colourful pixels count more than grey ones
    r += d[i]! * w; g += d[i + 1]! * w; b += d[i + 2]! * w; n += w
  }
  r /= n; g /= n; b /= n
  const lift = Math.max(1, 150 / Math.max(r, g, b, 1)) // dark covers still glow
  return [r, g, b].map(v => Math.min(255, Math.round(v * lift))).join(', ')
}
