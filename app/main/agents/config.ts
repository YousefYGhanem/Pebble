import fs from 'node:fs'
import path from 'node:path'
import { replaceFile } from '../replace'

// Reading and writing other apps' config files, the same careful way for every agent:
// a file that is not valid JSON is never overwritten, a backup is made once (*.pebble-backup), writes are atomic.

export function readConfig<T extends object>(file: string): T {
  try { return JSON.parse(fs.readFileSync(file, 'utf8').replace(/^\uFEFF/, '')) } // Notepad's "UTF-8 with BOM" too
  catch (err) {
    if ((err as NodeJS.ErrnoException).code === 'ENOENT') return {} as T
    throw new Error(`Cannot read ${file}: ${(err as Error).message}`)
  }
}

/**
 * Writes the value in the file's own style (its indent, line ends and BOM), and not at all when nothing changed, so
 * connect then disconnect gives back the file as it was.
 */
export function writeConfig(file: string, value: unknown) {
  let old: string | null = null
  try { old = fs.readFileSync(file, 'utf8') } catch {}
  if (old !== null) try { if (JSON.stringify(JSON.parse(old.replace(/^\uFEFF/, ''))) === JSON.stringify(value)) return } catch {}
  const eol = old?.includes('\r\n') ? '\r\n' : '\n'
  const indent = /^([ \t]+)\S/m.exec(old ?? '')?.[1] ?? 2
  backup(file)
  writeText(file, (old?.startsWith('\uFEFF') ? '\uFEFF' : '') + JSON.stringify(value, null, indent).replace(/\n/g, eol) + eol)
}

export function backup(file: string) {
  const b = file + '.pebble-backup'
  if (fs.existsSync(file) && !fs.existsSync(b)) fs.copyFileSync(file, b)
}

export function writeText(file: string, text: string) {
  fs.mkdirSync(path.dirname(file), { recursive: true })
  fs.writeFileSync(file + '.tmp', text)
  replaceFile(file + '.tmp', file)
}

/** A command (name.exe / .cmd / no extension) is on the PATH. */
export function onPath(name: string): boolean {
  return (process.env.PATH ?? '').split(path.delimiter).some(dir => dir && ['.exe', '.cmd', ''].some(ext => {
    try { return fs.statSync(path.join(dir, name + ext)).isFile() } catch { return false }
  }))
}

export const fwd = (p: string) => p.replace(/\\/g, '/') // works in Git Bash, cmd and PowerShell alike

// Pebble's lines in a text file you own (a shell profile, a YAML config), between two marker comments, so they can be
// found, updated and removed again without touching anything else. '#' starts a comment in all of them.
const START = '# >>> pebble >>>', END = '# <<< pebble <<<'

/** A file you own as text: '' when it's missing; throws for one that isn't UTF-8 (a UTF-16 PowerShell profile, an ANSI file), which must never be rewritten. */
function readOwn(file: string): string {
  let bytes: Buffer
  try { bytes = fs.readFileSync(file) }
  catch (err) { if ((err as NodeJS.ErrnoException).code === 'ENOENT') return ''; throw err }
  const utf16 = bytes.length >= 2 && ((bytes[0] === 0xff && bytes[1] === 0xfe) || (bytes[0] === 0xfe && bytes[1] === 0xff))
  try { if (utf16) throw new Error('UTF-16'); return new TextDecoder('utf-8', { fatal: true }).decode(bytes) }
  catch { throw new Error(`Cannot read ${file}: it isn't saved as UTF-8 (save it as UTF-8 and try again)`) }
}

export function readBlock(file: string): string | null {
  let text: string
  try { text = readOwn(file) } catch { return null }
  const a = text.indexOf(START), b = text.indexOf(END)
  return a >= 0 && b > a ? text.slice(a, b + END.length) : null
}

/** Puts `body` between the markers (replacing an older block), or removes the block when body is null. */
export function setBlock(file: string, body: string | null, note: string) {
  let text: string
  try { text = readOwn(file) }
  catch (err) { if (body === null) return; throw err } // nothing of ours can be in a file we can't read
  const eol = text.includes('\r\n') ? '\r\n' : '\n'
  const a = text.indexOf(START), b = text.indexOf(END)
  if (a >= 0 && b > a) text = text.slice(0, a).replace(/(\r?\n)+$/, '') + text.slice(b + END.length).replace(/^\r?\n/, eol)
  if (body !== null) {
    const block = [`${START} ${note}`, ...body.split('\n'), END].join(eol)
    text = (text.trim() ? text.replace(/(\r?\n)*$/, eol + eol) : '') + block + eol
  }
  if (!text.trim() && !fs.existsSync(file)) return
  backup(file)
  writeText(file, text)
}

type Hook = { command?: string; [k: string]: unknown }
type Groups = Record<string, { hooks?: Hook[]; [k: string]: unknown }[]>

/** Removes the hooks that match from Claude-shaped `hooks` ({event: [{hooks: [...]}]}), dropping empty groups/events. */
export function stripGroups(hooks: Groups | undefined, ours: (h: Hook) => boolean): Groups | undefined {
  if (!hooks) return undefined
  for (const event of Object.keys(hooks)) {
    // only event lists of groups are hooks: anything else (Gemini's `disabled` list, an `enabled` flag) stays as it is
    if (!Array.isArray(hooks[event])) continue
    const groups = hooks[event]!.map(g => g && typeof g === 'object' && Array.isArray(g.hooks) ? { ...g, hooks: g.hooks.filter(h => !ours(h)) } : g)
      .filter(g => !(g && typeof g === 'object' && Array.isArray(g.hooks)) || g.hooks!.length)
    if (groups.length) hooks[event] = groups
    else delete hooks[event]
  }
  return Object.keys(hooks).length ? hooks : undefined
}

/**
 * `pebble-native hook relay`: passes a hook's JSON to Pebble and prints what the agent expects back, even when Pebble is
 * not running: `{}`, or with reply=continue `{"continue":true}` (Cursor's beforeSubmitPrompt must answer that way).
 * A preset name instead of JSON, because quotes inside a hook command break differently in bash, cmd and PowerShell.
 */
export const relay = (exe: string, agent: string, port: number, token: string, reply?: 'continue') =>
  `"${fwd(exe)}" hook relay --agent ${agent} --port ${port} --token ${token}${reply ? ` --reply ${reply}` : ''}`
