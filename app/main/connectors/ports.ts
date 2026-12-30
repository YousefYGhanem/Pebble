import { execFile } from 'node:child_process'
import path from 'node:path'
import { inWords } from '../../shared/i18n'

// Ending a dev server from its card: which program listens on a port (netstat), what it is (tasklist), then end it.

/** The processes that listen on this port, from `netstat -ano`. A listener has no other side (":0"); the state's name is translated by Windows. */
export function listeners(netstat: string, port: number): number[] {
  const out = new Set<number>()
  for (const line of netstat.split('\n')) {
    const [proto, local, remote, ...rest] = line.trim().split(/\s+/)
    if (proto === 'TCP' && local?.endsWith(`:${port}`) && remote?.endsWith(':0')) out.add(Number(rest.at(-1)))
  }
  return [...out].filter(p => Number.isInteger(p))
}

/** Programs that listen for others (containers, Linux, Windows itself): ending one would end much more than the server. */
const SHARED = /^(system|svchost|services|lsass|wininit|vmms|vmcompute|vmwp|wslrelay|wslhost|wslservice|com\.docker\..*|docker.*|podman.*|gvproxy|electron|pebble.*)(\.exe)?$/i
export const isShared = (pid: number, name: string) => pid <= 4 || !name || SHARED.test(name)

const run = (exe: string, args: string[]) => new Promise<string>((resolve, reject) =>
  execFile(path.join(process.env.SystemRoot ?? 'C:\\Windows', 'System32', exe), args, { windowsHide: true, timeout: 10_000, maxBuffer: 8 << 20 }, (err, out) => (err ? reject(err) : resolve(out))))

export async function stopPort(port: number): Promise<void> {
  const pids = listeners(await run('netstat.exe', ['-ano']), port)
  if (!pids.length) throw new Error(inWords('x.localhost.nobody', { n: port }))
  const names = await Promise.all(pids.map(async pid => /^"([^"]+)"/.exec((await run('tasklist.exe', ['/FI', `PID eq ${pid}`, '/FO', 'CSV', '/NH'])).trim())?.[1] ?? ''))
  // all of them are looked at before any is ended
  pids.forEach((pid, i) => { if (pid === process.pid || isShared(pid, names[i]!)) throw new Error(names[i] ? inWords('x.localhost.owner', { name: names[i]! }) : inWords('x.localhost.other')) })
  for (const [i, pid] of pids.entries()) {
    try { process.kill(pid) } catch (err) { if ((err as NodeJS.ErrnoException).code !== 'ESRCH') throw new Error(inWords('x.localhost.cannot', { name: names[i]! })) }
  }
}
