// GitHub every 2 minutes: review requests, unread notifications, and the checks of your own open pull requests.
// While CI runs on one of them, the island shows it live (checks done of all) and looks every 30 seconds; when it
// ends you hear whether it passed or failed.
const API = 'https://api.github.com'
const opts = { auth: 'token', headers: { Accept: 'application/vnd.github+json', 'X-GitHub-Api-Version': '2022-11-28' } }

/** A commit's check runs, summed up: how many, how many finished, how many failed, still running. */
function ciState(runs) {
  const total = runs.length, done = runs.filter(r => r.status === 'completed').length
  const failed = runs.filter(r => ['failure', 'timed_out', 'cancelled', 'action_required'].includes(r.conclusion)).length
  return { total, done, failed, running: done < total }
}

/** GitHub would merge it, and nothing speaks against it: "unstable" is a failed or waiting status that is no check run. */
const canMerge = pr => pr.mergeable === true && !['unstable', 'blocked', 'behind'].includes(pr.mergeable_state)

/** What you can do with one of your own pull requests: run failed checks again, or merge once everything passed. */
function buttonsFor(pr) {
  if (pr.ci.running) return []
  if (pr.ci.failed) return [{ id: 'rerun', label: 'Run again' }]
  // more checks than one page shows: not known to have passed
  return pr.mergeable && pr.all && !pr.draft ? [{ id: 'merge', label: 'Merge', sure: true }] : []
}

/** GitHub's no, in words. */
function why(status, message) {
  if (status === 401 || status === 403 || status === 404) return 'Your GitHub token may not do this: give it write access'
  if (status === 409) return 'New commits came in: look at it again first'
  return message || `GitHub answered ${status}`
}

module.exports = pebble => {
  let known = new Map() // row → the pull request as the card shows it
  async function change(path, method, body) {
    const r = await pebble.fetch(`${API}/repos/${path}`, { ...opts, method, headers: { ...opts.headers, 'Content-Type': 'application/json' }, body: JSON.stringify(body || {}) })
    if (r.ok) return
    let said = ''
    try { const j = r.json(); said = [j.message, ...(j.errors || []).map(e => (typeof e === 'string' ? e : e.message))].filter(Boolean).join(': ') } catch { /* no words */ }
    throw new Error(why(r.status, said))
  }
  pebble.onAction(async ({ row, button }) => {
    const pr = known.get(row)
    if (!pr) throw new Error('This pull request is not open any more')
    if (button === 'approve') { await change(`${pr.repo}/pulls/${pr.number}/reviews`, 'POST', { event: 'APPROVE' }); approved.set(row, Date.now()) }
    if (button === 'merge') {
      const repo = await pebble.fetchJSON(`${API}/repos/${pr.repo}`, opts)
      const merge_method = repo.allow_merge_commit === false ? (repo.allow_squash_merge === false ? 'rebase' : 'squash') : 'merge'
      await change(`${pr.repo}/pulls/${pr.number}/merge`, 'PUT', { sha: pr.sha, merge_method }) // only the commit the card showed
    }
    if (button === 'rerun') {
      const { workflow_runs } = await pebble.fetchJSON(`${API}/repos/${pr.repo}/actions/runs?head_sha=${pr.sha}&per_page=50`, opts)
      const failed = workflow_runs.filter(r => ['failure', 'timed_out', 'cancelled'].includes(r.conclusion))
      if (!failed.length) throw new Error('These checks do not run on GitHub Actions: run them again where they live')
      for (const r of failed) await change(`${pr.repo}/actions/runs/${r.id}/rerun-failed-jobs`, 'POST')
      await new Promise(done => pebble.after(3000, done)) // GitHub needs a moment to say they run
    }
    await look().catch(err => pebble.log('looking again:', err.message)) // what you asked for is done, even if this fails
  })
  const approved = new Map() // when you approved it: GitHub's search still lists it for a while
  let soon = false // a quick look is already planned
  async function look() {
    const reviews = await pebble.fetchJSON(`${API}/search/issues?q=${encodeURIComponent('is:open is:pr review-requested:@me archived:false')}&per_page=5`, opts)
    // a fine-grained token may not read notifications (GitHub only lets classic ones): the rest still works
    const notes = await pebble.fetchJSON(`${API}/notifications?per_page=50`, opts).catch(() => null)
    const mine = await pebble.fetchJSON(`${API}/search/issues?q=${encodeURIComponent('is:open is:pr author:@me archived:false')}&per_page=5`, opts)

    // CI of your own pull requests: the head commit's check runs (at most 5 PRs)
    const prs = []
    for (const pr of mine.items) {
      const repo = pr.repository_url.replace(`${API}/repos/`, '')
      const full = await pebble.fetchJSON(`${API}/repos/${repo}/pulls/${pr.number}`, opts)
      if (full.state === 'closed') continue // merged a moment ago: the search still lists it
      const runs = await pebble.fetchJSON(`${API}/repos/${repo}/commits/${full.head.sha}/check-runs?per_page=100`, opts)
      prs.push({ id: `${repo}#${pr.number}`, title: pr.title, number: pr.number, repo, mergeable: canMerge(full), draft: !!pr.draft, url: pr.html_url, sha: full.head.sha, ci: ciState(runs.check_runs), all: runs.total_count <= runs.check_runs.length })
    }
    const failing = prs.filter(p => p.ci.failed)
    const running = prs.filter(p => p.ci.running && p.ci.total)

    // live on the island while CI runs (the first one; the card lists the rest)
    const r = running[0]
    if (r) {
      pebble.widget('ci', { kind: 'activity', title: `${r.repo.split('/')[1]} #${r.number}`, text: `CI ${r.ci.done}/${r.ci.total}${r.ci.failed ? ` · ${r.ci.failed} failed` : ''}`, icon: 'run',
        tone: r.ci.failed ? 'error' : 'info', progress: Math.round((r.ci.done / r.ci.total) * 100), link: `${r.url}/checks` })
      if (!soon) { soon = true; pebble.after(30_000, () => { soon = false; return look() }) }
    } else pebble.remove('ci')

    const asked = reviews.items.map(i => ({ repo: i.repository_url.replace(`${API}/repos/`, ''), number: i.number, title: i.title, url: i.html_url }))
      .map(i => ({ ...i, id: `${i.repo}#${i.number}` })).filter(i => !(Date.now() - approved.get(i.id) < 180_000))
    known = new Map([...prs, ...asked].map(p => [p.id, p]))
    const name = p => `${p.repo.split('/')[1]} #${p.number}`
    const n = Math.max(0, reviews.total_count - (reviews.items.length - asked.length))
    pebble.widget('count', { kind: 'chip', text: `${n ? n + ' review' + (n > 1 ? 's' : '') : '✓'}${notes?.length ? ' · ' + notes.length + ' unread' : ''}`, tone: failing.length ? 'error' : n ? 'warn' : 'ok' })
    pebble.widget('card', {
      kind: 'card', title: 'GitHub', icon: 'agents',
      text: n ? `${n} review${n > 1 ? 's' : ''} for you` : 'No reviews waiting',
      tone: failing.length ? 'error' : n ? 'warn' : 'ok',
      rows: [
        ...asked.slice(0, 3).map(i => ({ id: i.id, text: i.title, sub: `${name(i)} · waits for your review`, tone: 'warn', link: i.url, buttons: [{ id: 'approve', label: 'Approve', sure: true }] })),
        ...prs.map(p => ({ id: p.id, text: p.title, link: p.url, buttons: buttonsFor(p),
          tone: p.ci.failed ? 'error' : p.ci.running ? 'info' : 'ok',
          sub: `${name(p)}${p.draft ? ' · draft' : ''}${p.ci.failed ? ` · ${p.ci.failed} check${p.ci.failed > 1 ? 's' : ''} failed` : p.ci.running ? ` · checks ${p.ci.done}/${p.ci.total}` : p.ci.total ? ' · checks passed' : ''}` }))
      ],
      lines: notes ? [`${notes.length} unread notification${notes.length === 1 ? '' : 's'}`] : [],
      link: n ? 'https://github.com/pulls/review-requested' : 'https://github.com/notifications'
    })

    // tell once per new review request, per failed commit, and when CI you watched run has passed
    const seen = pebble.store.get('seen') || []
    const wasRunning = pebble.store.get('running') || []
    for (const i of reviews.items) if (!seen.includes('r' + i.id)) pebble.notify({ title: 'Review requested', body: i.title, link: i.html_url })
    for (const f of failing) if (!seen.includes('f' + f.sha) && !f.ci.running) pebble.notify({ title: 'CI failed', body: f.title, link: `${f.url}/checks` })
    for (const p of prs) if (wasRunning.includes(p.sha) && !p.ci.running && !p.ci.failed) pebble.notify({ title: 'CI passed', body: p.title, link: p.url })
    pebble.store.set('running', running.map(p => p.sha))
    pebble.store.set('seen', [...reviews.items.map(i => 'r' + i.id), ...failing.filter(f => !f.ci.running).map(f => 'f' + f.sha)].slice(-100))
  }
  pebble.every('2m', look)
}
module.exports.ciState = ciState
module.exports.buttonsFor = buttonsFor
