import fs from 'node:fs'
import type { ProblemKind } from '../shared/settings-ui'

export const KIND_TITLES: Record<ProblemKind, string> = { crash: 'Crash', slow: 'Slow or stutters', broken: "Doesn't work", other: 'Problem' }
/** GitHub refuses very long new-issue links; the log is trimmed to keep the whole link under this */
const MAX_URL = 7500

export interface ProblemReport {
  kind: ProblemKind
  text: string
  /** "Pebble 0.5.3" (or "Pebble Native 0.1.0") */
  app: string
  windows: string
  diagnostics?: string
  log?: string
  /** your user folder, written as ~ so your name stays out of the report */
  home: string
}

/** your user folder as ~ (Windows paths ignore case: C:\Users\Sam and c:\users\sam are the same folder) */
export function hideHome(home: string): (s: string) => string {
  const re = new RegExp(home.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), 'gi')
  return s => (home ? s.replace(re, '~') : s)
}

/**
 * Settings → Advanced → Report a problem: a new issue on GitHub (.github/ISSUE_TEMPLATE/problem.yml, labelled bug and
 * electron) with everything filled in. Nothing is posted from Pebble: you read it on GitHub and press Create there.
 * Once it is posted, .github/workflows/tidy-issue.yml has Pip's free AI write its title and fix the spelling.
 */
export function problemUrl(r: ProblemReport): string {
  const hide = hideHome(r.home)
  const first = hide(r.text.trim()).split('\n')[0]!.slice(0, 80)
  const fields: Record<string, string> = {
    template: 'problem.yml',
    title: `${KIND_TITLES[r.kind]}: ${first || 'describe it here'}`,
    what: hide(r.text.trim()),
    version: `${r.app} on ${r.windows}`,
    diagnostics: hide(r.diagnostics ?? '')
  }
  const url = (log: string) => `https://github.com/YousefYGhanem/Pebble/issues/new?${new URLSearchParams({ ...fields, log })}`
  // the newest lines matter most: drop the oldest until the link fits
  let lines = hide(r.log ?? '').split('\n')
  while (lines.length > 1 && url(lines.join('\n')).length > MAX_URL) lines = lines.slice(Math.ceil(lines.length / 8))
  const full = url(lines.join('\n'))
  if (full.length <= MAX_URL) return full
  // still too long (a very long description): your words stay, the rest you can paste on GitHub
  fields.diagnostics = ''
  return url('')
}

/** the log's last lines (already free of tokens and keys: log.ts masks them when writing) */
export function recentLog(file: string, lines = 60): string {
  try { return fs.readFileSync(file, 'utf8').trimEnd().split('\n').slice(-lines).join('\n') } catch { return '' }
}
