<script lang="ts">
  // Pebble Native (experimental): its own pre-releases, tagged native-v*. Never GitHub's "latest" (that stays Pebble).
  import { onMount } from 'svelte'
  import { site } from '../lib/i18n.svelte'
  import { reveal, inView } from '../lib/motion'
  import { image } from '../lib/images'

  const n = $derived(site.c.native)
  const shot = image('native-open')
  const RELEASES = 'https://github.com/YousefYGhanem/Pebble/releases?q=native&expanded=true'
  let href = $state(RELEASES)
  let version = $state('')
  /** the bars grow once the comparison scrolls into view */
  let shown = $state(false)

  onMount(() => {
    fetch('https://api.github.com/repos/YousefYGhanem/Pebble/releases?per_page=30')
      .then(r => (r.ok ? r.json() : Promise.reject(new Error(String(r.status)))))
      .then((list: { tag_name?: unknown; assets?: { name?: unknown; browser_download_url?: unknown }[] }[]) => {
        const r = list.find(x => typeof x.tag_name === 'string' && /^native-v\d[\w.-]{0,20}$/.test(x.tag_name))
        if (!r) return
        version = (r.tag_name as string).slice('native-'.length)
        const url = r.assets?.find(a => typeof a.name === 'string' && /\.exe$/i.test(a.name))?.browser_download_url
        // only ever link to GitHub itself
        if (typeof url === 'string' && url.startsWith('https://github.com/')) href = url
      })
      .catch(() => { /* keep the releases page */ })
  })
</script>

<section id="native" class="native" aria-labelledby="native-title">
  <div class="container">
    <div class="grid" use:reveal>
      <div class="words">
        <p class="kicker">{n.kicker} <span class="badge">{n.badge}</span> <span class="badge warn">{n.experimental}</span></p>
        <h2 id="native-title">{n.title}</h2>
        <p class="lead">{n.text}</p>
        <a class="button" {href} rel="noopener">{n.button}{version ? ` · ${version}` : ''}</a>
      </div>
      <img class="shot" src={shot} alt={n.alt} width="824" height="480" loading="lazy" decoding="async" />
    </div>

    <div class="warning" role="note" aria-labelledby="native-warning" use:reveal={80}>
      <h3 id="native-warning"><span aria-hidden="true">⚠</span> {n.warningTitle}</h3>
      <ul>{#each n.warning as w (w)}<li>{w}</li>{/each}</ul>
    </div>

    <div class="cards">
      <div class="card stats" use:reveal={120} use:inView={{ onchange: v => { if (v) shown = true }, threshold: 0.3 }}>
        <h3>{n.statsTitle}</h3>
        <p class="legend" aria-hidden="true"><span class="dot n"></span>{n.legend.native}<span class="dot e"></span>{n.legend.electron}</p>
        <dl>
          {#each n.stats as s, i (s.label)}
            <div class="stat" style="--i: {i}">
              <dt>{s.label}</dt>
              <dd>
                <span class="row"><span class="bar n" class:on={shown} style="--w: {Math.max(2, (s.n / Math.max(s.n, s.e)) * 100)}%"></span><span class="val n">{n.legend.native}: {s.nl}</span></span>
                <span class="row"><span class="bar e" class:on={shown} style="--w: {Math.max(2, (s.e / Math.max(s.n, s.e)) * 100)}%"></span><span class="val">{n.legend.electron}: {s.el}</span></span>
              </dd>
            </div>
          {/each}
        </dl>
        <p class="small">{n.statsNote}</p>
      </div>

      <div class="card" use:reveal={160}>
        <h3>{n.compareTitle}</h3>
        <div class="table-wrap">
          <table>
            <thead><tr>{#each n.compareHead as h, i (i)}<th scope="col" class:native-col={i === 2}>{h}</th>{/each}</tr></thead>
            <tbody>
              {#each n.compare as [label, e, nv] (label)}
                <tr><th scope="row">{label}</th><td>{e}</td><td class="native-col">{nv}</td></tr>
              {/each}
            </tbody>
          </table>
        </div>
        <h3 class="missing-title">{n.missingTitle}</h3>
        <ul class="missing">{#each n.missing as m (m)}<li>{m}</li>{/each}</ul>
        <p class="small">{n.note}</p>
      </div>
    </div>
  </div>
</section>

<style>
  .native { padding-block: var(--section-pad); }
  .grid { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.15fr); gap: clamp(2rem, 5vw, 4rem); align-items: center; }
  @media (max-width: 860px) { .grid { grid-template-columns: 1fr; } }
  .kicker { display: flex; flex-wrap: wrap; align-items: center; gap: 0.6rem; margin: 0 0 0.75rem; color: var(--faint); font-size: 0.85rem; letter-spacing: 0.04em; }
  .badge { padding: 0.15rem 0.6rem; border-radius: 999px; border: 1px solid rgb(83 228 255 / 0.45); color: var(--cyan); background: rgb(83 228 255 / 0.07); font-size: 0.75rem; letter-spacing: 0; }
  .badge.warn { border-color: rgb(255 159 10 / 0.5); color: #ffb340; background: rgb(255 159 10 / 0.08); }
  h2 { margin: 0; }
  h3 { margin: 0 0 0.75rem; font-size: 1rem; }
  .lead { margin: 1rem 0 1.5rem; }
  .button {
    display: inline-block; padding: 0.7rem 1.3rem; border-radius: 999px; font-weight: 600; text-decoration: none;
    border: 1px solid rgb(255 255 255 / 0.18); color: inherit; background: rgb(255 255 255 / 0.04);
    transition: background 0.2s, border-color 0.2s;
  }
  .button:hover { background: rgb(255 255 255 / 0.09); border-color: rgb(255 255 255 / 0.3); }
  .button:focus-visible { outline: 2px solid var(--lavender); outline-offset: 3px; }
  /* the capture is the island over a transparent window: crop to the island */
  .shot { inline-size: 100%; block-size: auto; aspect-ratio: 824 / 300; /* the island with its page row: the capture is 824x480 with room below */ object-fit: cover; object-position: top; border-radius: 1.25rem; }

  .warning {
    margin-block: clamp(2rem, 5vw, 3rem) 1.5rem; padding: 1.1rem 1.4rem; border-radius: var(--r-md);
    border: 1px solid rgb(255 159 10 / 0.35); background: rgb(255 159 10 / 0.06);
  }
  .warning h3 { color: #ffb340; }
  .warning ul { margin: 0; padding-inline-start: 1.2rem; color: var(--muted); }
  .warning li { margin: 0.3rem 0; }

  .cards { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 1.5rem; }
  @media (max-width: 860px) { .cards { grid-template-columns: 1fr; } }
  .card { padding: 1.5rem; border-radius: var(--r-lg); border: 1px solid var(--stroke); background: var(--surface); box-shadow: var(--highlight); }

  .legend { display: flex; align-items: center; gap: 0.4rem; margin: 0 0 1rem; color: var(--faint); font-size: 0.8rem; }
  .legend .e { margin-inline-start: 0.8rem; }
  .dot { inline-size: 0.6rem; block-size: 0.6rem; border-radius: 50%; }
  .dot.n, .bar.n { background: linear-gradient(90deg, var(--accent), var(--cyan)); }
  .dot.e, .bar.e { background: rgb(255 255 255 / 0.22); }
  dl { margin: 0; display: grid; gap: 0.9rem; }
  dt { font-size: 0.85rem; color: var(--muted); margin-block-end: 0.35rem; }
  dd { margin: 0; display: grid; gap: 0.3rem; }
  .row { display: flex; align-items: center; gap: 0.6rem; }
  .bar {
    block-size: 0.55rem; border-radius: 999px; inline-size: 0; flex: none; max-inline-size: 60%;
    transition: inline-size 1s var(--ease-out) calc(var(--i) * 90ms);
  }
  .bar.on { inline-size: calc(var(--w) * 0.6); }
  .val { font-size: 0.78rem; color: var(--faint); white-space: nowrap; }
  .val.n { color: var(--text); }
  @media (prefers-reduced-motion: reduce) { .bar { transition: none; } }

  .table-wrap { overflow-x: auto; }
  table { inline-size: 100%; border-collapse: collapse; font-size: 0.85rem; }
  th, td { padding: 0.55rem 0.5rem; text-align: start; vertical-align: top; border-block-end: 1px solid var(--stroke); }
  thead th { color: var(--faint); font-weight: 600; font-size: 0.78rem; }
  tbody th { color: var(--muted); font-weight: 500; white-space: nowrap; }
  td { color: var(--muted); }
  .native-col { color: var(--text); }
  thead .native-col { color: var(--cyan); }
  .missing-title { margin-block-start: 1.5rem; }
  .missing { margin: 0; padding-inline-start: 1.2rem; color: var(--faint); }
  .missing li { margin: 0.25rem 0; }
  .small { color: var(--faint); font-size: 0.82rem; margin: 1.25rem 0 0; }
</style>
