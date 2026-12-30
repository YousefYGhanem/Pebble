// The next events from an iCal (.ics) link. The address itself is a secret (anyone who has it can read your calendar):
// Pebble keeps it encrypted and puts it in when this script fetches "secret:ics".
// shortcut: repeating events (RRULE) expand for DAILY, WEEKLY (with BYDAY), MONTHLY and YEARLY with INTERVAL, COUNT,
// UNTIL and EXDATE; other rules (BYMONTHDAY, BYSETPOS, monthly BYDAY) show their first date, a moved single meeting
// (RECURRENCE-ID) shows next to its series, and named time zones are read as this PC's local time. A full iCal
// engine would handle all of it.
function unfold(text) { return text.replace(/\r?\n[ \t]/g, '') }

function when(v) {
  const m = /^(\d{4})(\d{2})(\d{2})(?:T(\d{2})(\d{2})(\d{2})(Z)?)?$/.exec(v.trim())
  if (!m) return null
  const [, y, mo, d, h = '00', mi = '00', s = '00', z] = m
  return z ? new Date(Date.UTC(+y, +mo - 1, +d, +h, +mi, +s)) : new Date(+y, +mo - 1, +d, +h, +mi, +s)
}

// an online meeting's address in the event (Teams, Zoom, Meet, Webex): the island offers to join it
const JOIN = /https:\/\/(?:teams\.microsoft\.com\/l\/meetup-join|teams\.live\.com\/meet|[\w.-]*zoom\.us\/(?:j|my|w)|meet\.google\.com|[\w.-]*webex\.com\/(?:meet|join|[\w.-]+\/j\.php))[^\s"<>\\,;]*/i
function joinLink(block) { const m = JOIN.exec(block.replace(/\\n/g, ' ').replace(/\\,/g, ',')); return m ? m[0] : '' }

const DAYS = ['SU', 'MO', 'TU', 'WE', 'TH', 'FR', 'SA']

/** The first time a repeating event happens after `after` (ms), from its first `start`; null when the series has ended. */
function nextOf(start, rrule, exdates, after) {
  const r = Object.fromEntries(rrule.split(';').map(p => p.split('=')))
  const step = Math.max(1, Number(r.INTERVAL) || 1), count = Number(r.COUNT) || Infinity, until = r.UNTIL ? when(r.UNTIL) : null
  const byday = r.BYDAY ? r.BYDAY.split(',').map(d => DAYS.indexOf(d.slice(-2))) : null
  if (r.BYMONTHDAY || r.BYSETPOS || r.BYMONTH || (byday && r.FREQ !== 'WEEKLY') || !['DAILY', 'WEEKLY', 'MONTHLY', 'YEARLY'].includes(r.FREQ)) return start
  const skip = new Set(exdates.map(d => d.getTime()))
  const weekOf = d => Math.floor((new Date(d.getFullYear(), d.getMonth(), d.getDate()) - new Date(start.getFullYear(), start.getMonth(), start.getDate() - start.getDay())) / 604_800_000 + 0.01)
  let seen = 0
  // local dates, so a 9:00 meeting stays at 9:00 across a daylight-saving change
  for (let i = 0; i < 20000; i++) {
    const d = new Date(start)
    if (r.FREQ === 'DAILY') d.setDate(d.getDate() + i * step)
    else if (r.FREQ === 'WEEKLY' && byday) { d.setDate(d.getDate() + i); if (weekOf(d) % step || !byday.includes(d.getDay())) continue }
    else if (r.FREQ === 'WEEKLY') d.setDate(d.getDate() + i * 7 * step)
    else if (r.FREQ === 'MONTHLY') { d.setMonth(d.getMonth() + i * step); if (d.getDate() !== start.getDate()) continue } // no 31 February
    else { d.setFullYear(d.getFullYear() + i * step); if (d.getMonth() !== start.getMonth()) continue }
    if ((until && d > until) || ++seen > count) return null
    if (d.getTime() > after && !skip.has(d.getTime())) return d
  }
  return null
}

function parseIcs(text, now = Date.now()) {
  return (unfold(text).match(/BEGIN:VEVENT[\s\S]*?END:VEVENT/g) || []).map(b => {
    // the value starts at the first ':' outside quotes (Outlook: DTSTART;TZID="(UTC+01:00) Amsterdam":2026…)
    const all = k => [...b.matchAll(new RegExp(`^${k}(?:;(?:"[^"]*"|[^:"\\n])*)?:(.*)$`, 'gm'))].map(m => m[1].trim())
    const get = k => all(k)[0] || ''
    const allDay = /DTSTART;VALUE=DATE:/.test(b)
    let start = when(get('DTSTART'))
    // a repeating event: its next time (one still worth showing: today's all-day one, a meeting you may still join)
    if (start && get('RRULE')) start = nextOf(start, get('RRULE'), all('EXDATE').flatMap(v => v.split(',')).map(when).filter(Boolean), now - (allDay ? 86_400_000 : 600_000))
    return {
      title: get('SUMMARY').replace(/\\,/g, ',').replace(/\\n/g, ' ') || '',
      start,
      allDay,
      join: joinLink(b)
    }
  }).filter(e => e.start)
}

module.exports = pebble => {
  let events = []
  // still worth showing: an all-day event all its day, others until a minute after they start
  const live = e => e.start.getTime() > Date.now() - (e.allDay ? 86_400_000 : 60_000)
  // a minute or two before an online meeting until ten minutes into it: "Join" on the island
  const joinNow = () => {
    const m = events.find(e => e.join && !e.allDay && e.start - Date.now() <= 120_000 && Date.now() - e.start <= 600_000)
    if (m) pebble.widget('join', { kind: 'activity', title: m.title, text: pebble.t('join'), icon: 'jump', link: m.join, since: m.start.getTime() })
    else pebble.remove('join')
  }
  pebble.every('5m', async () => {
    events = parseIcs(await pebble.fetchText('secret:ics'))
      
      .map(e => ({ ...e, title: e.title || pebble.t('untitled') }))
      .filter(e => live(e) || (e.join && e.start.getTime() > Date.now() - 600_000))
      .sort((a, b) => a.start - b.start)
    joinNow()
    // the next check is at the meeting's two-minute mark and at its end of joining, not just every five minutes
    for (const e of events.filter(x => x.join && !x.allDay).slice(0, 3)) {
      for (const at of [e.start - 120_000, e.start.getTime() + 601_000]) if (at > Date.now() && at - Date.now() < 300_000) pebble.after(at - Date.now(), joinNow)
    }
    events = events.filter(e => live(e) || e.join)
    const next = events.find(live)
    if (!next) { pebble.remove('card'); pebble.remove('next'); return }
    const mins = Math.round((next.start - Date.now()) / 60000)
    const soon = mins < 60 && !next.allDay
    const at = next.allDay ? next.start.toLocaleDateString(pebble.locale) : next.start.toLocaleTimeString(pebble.locale, { hour: '2-digit', minute: '2-digit' })
    pebble.widget('card', { kind: 'card', title: pebble.t('next'), icon: 'focus', text: next.title, lines: [soon ? pebble.t('in', { n: mins }) : at, ...events.slice(1, 3).map(e => e.title)],
      events: events.filter(e => !e.allDay).slice(0, 12).map(e => ({ title: e.title, at: e.start.getTime() })) })
    pebble.widget('next', { kind: 'chip', text: soon ? `${next.title.slice(0, 18)} · ${pebble.t('in', { n: mins })}` : at })
    const due = next.start - Number(pebble.settings.remindMinutes ?? 5) * 60_000
    if (!next.allDay && due > Date.now() && due - Date.now() < 300_000) pebble.after(due - Date.now() + 1000, () => remindOf(next))
    remindOf(next)
  })
  function remindOf(next) {
    const remind = Number(pebble.settings.remindMinutes ?? 5), key = next.title + next.start.getTime()
    const mins = Math.round((next.start - Date.now()) / 60000)
    if (!next.allDay && mins <= remind && mins >= 0 && pebble.store.get('reminded') !== key) {
      pebble.notify({ title: next.title, body: pebble.t(mins === 1 ? 'starts1' : 'starts', { n: mins }), link: next.join || undefined })
      pebble.store.set('reminded', key)
    }
  }
}
module.exports.parseIcs = parseIcs
module.exports.joinLink = joinLink
