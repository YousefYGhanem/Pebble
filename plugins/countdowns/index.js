// Countdowns: days until the dates you listed, worked out on this PC every hour (and at midnight).

/** "Name: 2026-12-31" or "Name: 2026-12-01 09:00" → { name, at } (local time); lines that are not dates are left out. */
function parse(lines) {
  const out = []
  for (const line of lines || []) {
    const m = /^(.*?)[:\-–]\s*(\d{4})-(\d{2})-(\d{2})(?:[ T](\d{1,2}):(\d{2}))?\s*$/.exec(String(line).trim())
    if (!m) continue
    const at = new Date(Number(m[2]), Number(m[3]) - 1, Number(m[4]), Number(m[5] || 0), Number(m[6] || 0)).getTime()
    if (Number.isFinite(at)) out.push({ name: m[1].trim() || '–', at })
  }
  return out.sort((a, b) => a.at - b.at)
}

/** The local calendar day a moment falls on (a whole number). */
const day = d => { const x = new Date(d); return Date.UTC(x.getFullYear(), x.getMonth(), x.getDate()) / 86_400_000 }

/** Its word and number: today, tomorrow, 12 days (whole calendar days), or 3 hours on the day itself when a time was given. */
function left(at, now) {
  const days = day(at) - day(now)
  if (days === 0 && at > now && new Date(at).getHours() + new Date(at).getMinutes() > 0) return ['hours', Math.max(1, Math.round((at - now) / 3_600_000))]
  return days === 0 ? ['today'] : days === 1 ? ['tomorrow'] : ['days', days]
}

module.exports = pebble => {
  const dates = parse(pebble.settings.dates)
  const say = (at, now) => { const [word, n] = left(at, now); return pebble.t(word, { n }) }
  const show = () => {
    const now = Date.now()
    const next = dates.filter(d => day(d.at) >= day(now)) // a date stays "today" until its own day ends, not 24 h after its time
    if (!next.length) { pebble.remove('chip'); pebble.widget('card', { kind: 'card', title: pebble.t('title'), icon: 'focus', text: pebble.t('none'), lines: [pebble.t('add')] }); return }
    const first = next[0]
    pebble.widget('chip', { kind: 'chip', text: `${first.name} · ${say(first.at, now)}`, tone: left(first.at, now)[0] === 'today' ? 'ok' : 'info' })
    pebble.widget('card', { kind: 'card', title: pebble.t('title'), icon: 'focus', text: `${first.name}: ${say(first.at, now)}`, lines: next.slice(1, 5).map(d => `${d.name}: ${say(d.at, now)}`) })
    // the day (or the moment) arrives: once
    const told = pebble.store.get('told') || []
    for (const d of dates) if (d.at <= now && now - d.at < 86_400_000 && !told.includes(d.name + d.at)) { pebble.notify({ title: d.name, body: pebble.t('is') }); told.push(d.name + d.at) }
    pebble.store.set('told', told.slice(-50))
  }
  pebble.every('1h', show)
  // and right after midnight, so "tomorrow" turns into "today" on time
  const midnight = new Date(); midnight.setHours(24, 0, 5, 0)
  pebble.after(midnight.getTime() - Date.now(), show)
}
module.exports.parse = parse
module.exports.left = left
