import type { Theme } from '../shared/settings'

/** Theme tokens → CSS variables on :root (fontSize → --font-size; numbers become px). */
export function applyTheme(theme: Theme) {
  const root = document.documentElement.style
  for (const [k, v] of Object.entries(theme.tokens)) {
    root.setProperty('--' + k.replace(/[A-Z]/g, m => '-' + m.toLowerCase()), typeof v === 'number' ? `${v}px` : v)
  }
  // Windows' own scrollbars and popups follow: dark on a dark theme, light on Mist
  root.colorScheme = isDark(String(theme.tokens.background ?? '#000')) ? 'dark' : 'light'
}

/** Whether a #rrggbb colour is dark (relative luminance under half). */
export function isDark(hex: string): boolean {
  const m = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})/i.exec(hex)
  if (!m) return true
  const [r, g, b] = m.slice(1).map(x => { const c = parseInt(x, 16) / 255; return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4 })
  return 0.2126 * r! + 0.7152 * g! + 0.0722 * b! < 0.5
}
