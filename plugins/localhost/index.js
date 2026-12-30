// Local servers: every 15 seconds, which of your dev servers answer on this PC. Any answer (even a 404) means it is
// up; no answer means it is not running. Nothing leaves the PC.

/** The ports to watch, from the setting ("5173", ":5173", "localhost:5173"): whole numbers 1–65535, each once. */
function ports(list) {
  const out = []
  for (const p of list || []) {
    const n = Number(String(p).trim().replace(/^(https?:\/\/)?(localhost|127\.0\.0\.1)?:?/i, '').replace(/\/.*$/, ''))
    if (Number.isInteger(n) && n > 0 && n < 65536 && !out.includes(n)) out.push(n)
  }
  return out.slice(0, 12)
}

module.exports = pebble => {
  const watch = ports(pebble.settings.ports)
  // what answered at the last look, since Pebble started (not kept: after a reboot every server is gone, and you know)
  let was = null
  const stopped = new Set() // the ones you stopped here: no news
  pebble.onAction(async ({ row }) => {
    const port = Number(row)
    stopped.add(port)
    try { await pebble.stopPort(port) } catch (err) { stopped.delete(port); throw err }
    await look()
  })
  async function look() {
    const up = []
    for (const port of watch) {
      try { await pebble.fetch(`http://localhost:${port}/`); up.push(port) } catch { /* not running */ }
    }
    if (up.length) {
      pebble.widget('chip', { kind: 'chip', text: `● ${up.map(p => ':' + p).join(' ')}`, tone: 'ok', link: `http://localhost:${up[0]}/` })
    } else pebble.remove('chip')
    pebble.widget('card', {
      kind: 'card', title: pebble.t('title'), icon: 'web', tone: up.length ? 'ok' : 'info',
      text: up.length ? pebble.t('running', { n: up.length }) : pebble.t('none'),
      rows: up.map(p => ({ id: String(p), text: `localhost:${p}`, tone: 'ok', link: `http://localhost:${p}/`, buttons: [{ id: 'stop', label: 'Stop', sure: true }] })),
      lines: watch.length > up.length ? [pebble.t('not', { ports: watch.filter(p => !up.includes(p)).join(', ') })] : [],
      link: up.length ? `http://localhost:${up[0]}/` : undefined
    })
    // one that was up and stopped answering
    if (was && pebble.settings.stopped !== false) for (const p of was) if (!up.includes(p) && !stopped.has(p)) pebble.notify({ title: pebble.t('stopped'), body: pebble.t('gone', { n: p }) })
    for (const p of up) stopped.delete(p)
    was = up
  }
  pebble.every('15s', look)
}
module.exports.ports = ports
