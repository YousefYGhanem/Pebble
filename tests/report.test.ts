import { test, expect } from 'vitest'
import { problemUrl } from '../app/main/report'
import { validSettingsAction } from '../app/shared/settings-ui'

const base = { kind: 'crash' as const, text: 'The island vanished\nafter I opened Music', app: 'Pebble 0.5.3', windows: 'Windows 10.0.26100', home: 'C:\\Users\\Sam' }
const fields = (url: string) => Object.fromEntries(new URL(url).searchParams)

test('a report opens the problem form on GitHub, filled in', () => {
  const f = fields(problemUrl({ ...base, diagnostics: '✓ Agent server — port 47821', log: 'INFO [app] started' }))
  expect(f).toEqual({
    template: 'problem.yml', title: 'Crash: The island vanished',
    what: base.text, version: 'Pebble 0.5.3 on Windows 10.0.26100',
    diagnostics: '✓ Agent server — port 47821', log: 'INFO [app] started'
  })
})

test('your user folder never reaches the report', () => {
  const url = problemUrl({ ...base, text: 'C:\\Users\\Sam\\Music broke', diagnostics: 'not found: C:\\Users\\Sam\\AppData\\x.exe', log: 'c:\\users\\sam\\a' })
  expect(decodeURIComponent(url).toLowerCase()).not.toContain('sam')
  expect(fields(url).diagnostics).toBe('not found: ~\\AppData\\x.exe')
})

test('a long log keeps its newest lines and the link stays short enough for GitHub', () => {
  const log = Array.from({ length: 400 }, (_, i) => `2026-12-05T10:00:00Z INFO [app] line ${i} ${'x'.repeat(40)}`).join('\n')
  const url = problemUrl({ ...base, log })
  expect(url.length).toBeLessThanOrEqual(7500)
  expect(fields(url).log).toContain('line 399')
  expect(fields(url).log).not.toContain('line 0 ')
})

test('only well-formed reports reach main', () => {
  expect(validSettingsAction({ do: 'report', kind: 'slow', text: 'stutters', diagnostics: true, log: false })).toBe(true)
  expect(validSettingsAction({ do: 'report', kind: 'nope', text: 'x', diagnostics: true, log: true })).toBe(false)
  expect(validSettingsAction({ do: 'report', kind: 'crash', text: 'x'.repeat(2001), diagnostics: true, log: true })).toBe(false)
  expect(validSettingsAction({ do: 'open', what: 'bug' })).toBe(false)
})

test("Pip's title and spelling fixes are used only when they look right", async () => {
  const { parseTidy } = await import('../app/main/report')
  const text = 'the iland dissapears when i open musik'
  expect(parseTidy('Sure! {"title": "Island disappears when opening Music.", "text": "The island disappears when I open Music."}', text))
    .toEqual({ title: 'Island disappears when opening Music', text: 'The island disappears when I open Music.' })
  // not JSON, a rewrite far longer than yours, a title over two lines: yours stays
  expect(parseTidy('I cannot help with that', text)).toEqual({ text })
  expect(parseTidy(JSON.stringify({ title: 'x', text: 'word '.repeat(80) }), text).text).toBe(text)
  expect(parseTidy(JSON.stringify({ title: 'one\ntwo', text }), text).title).toBeUndefined()
})

test("the AI's title becomes the issue's title, after the kind", () => {
  const f = fields(problemUrl({ ...base, title: 'Island disappears when opening Music' }))
  expect(f.title).toBe('Crash: Island disappears when opening Music')
  expect(f.template).toBe('problem.yml')
})
