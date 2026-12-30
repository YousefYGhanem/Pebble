import en from '../../i18n/en.json'
import ar from '../../i18n/ar.json'
import es from '../../i18n/es.json'
import fr from '../../i18n/fr.json'
import de from '../../i18n/de.json'
import pt from '../../i18n/pt-BR.json'
import tr from '../../i18n/tr.json'
import ru from '../../i18n/ru.json'
import zh from '../../i18n/zh-CN.json'

// Words on screen come from i18n/<language>.json. To add a language, add its file there and a line below. A missing
// word falls back to English. {name} in a text is filled in from vars. (i18n/drafts holds languages not offered yet.)

export const WORDS: Record<string, Record<string, string>> = { en, ar, es, fr, de, 'pt-BR': pt, tr, ru, 'zh-CN': zh }

/** the languages Pebble offers: { id: "ar", name: "العربية" } */
export const LANGUAGES = Object.entries(WORDS).map(([id, words]) => ({ id, name: words['language.name'] ?? id }))

/** The first of Windows' languages Pebble speaks: exact, else the same language from elsewhere (pt-PT → pt-BR, zh-TW → zh-CN). */
export function languageFor(preferred: string[]): string {
  const base = (id: string) => id.split('-')[0].toLowerCase()
  for (const p of preferred) {
    const found = LANGUAGES.find(l => l.id.toLowerCase() === p.toLowerCase()) ?? LANGUAGES.find(l => base(l.id) === base(p))
    if (found) return found.id
  }
  return 'en'
}

export function translate(language: string, key: string, vars: Record<string, string | number> = {}): string {
  const s = WORDS[language]?.[key] ?? WORDS.en![key] ?? key
  return fill(s, vars)
}

export const fill = (s: string, vars: Record<string, string | number> = {}) => s.replace(/\{(\w+)\}/g, (m, k: string) => (k in vars ? String(vars[k]) : m))

let current = 'en'
/** The main process's language, for words made far from the settings (an error, a phone's page). */
export const speak = (language: string) => { current = language in WORDS ? language : 'en' }
export const spoken = () => current
export const inWords = (key: string, vars?: Record<string, string | number>) => translate(current, key, vars)

/** Every word whose key starts with prefix, without it ("x.weather." → { rain: "Rain in the next hour", … }). */
export const wordsOf = (language: string, prefix: string): Record<string, string> =>
  Object.fromEntries(Object.keys(WORDS.en!).filter(k => k.startsWith(prefix)).map(k => [k.slice(prefix.length), translate(language, k)]))

/** The word for key, or fallback when no language has one (a connector's own name, for example). */
export function translateOr(language: string, key: string, fallback: string): string {
  return WORDS[language]?.[key] ?? WORDS.en![key] ?? fallback
}
