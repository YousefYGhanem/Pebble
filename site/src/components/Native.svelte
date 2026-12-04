<script lang="ts">
  // Pebble Native (experimental): its own pre-releases, tagged native-v*. Never GitHub's "latest" (that stays Pebble).
  import { onMount } from 'svelte'
  import { site } from '../lib/i18n.svelte'
  import { reveal } from '../lib/motion'
  import { image } from '../lib/images'

  const n = $derived(site.c.native)
  const shot = image('native-open')
  const RELEASES = 'https://github.com/YousefYGhanem/Pebble/releases?q=native&expanded=true'
  let href = $state(RELEASES)
  let version = $state('')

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
  <div class="container grid" use:reveal>
    <div class="words">
      <p class="kicker">{n.kicker} <span class="badge">{n.badge}</span></p>
      <h2 id="native-title">{n.title}</h2>
      <p class="lead">{n.text}</p>
      <a class="button" {href} rel="noopener">{n.button}{version ? ` · ${version}` : ''}</a>
      <h3>{n.missingTitle}</h3>
      <ul>{#each n.missing as m (m)}<li>{m}</li>{/each}</ul>
      <p class="small">{n.note}</p>
    </div>
    <img class="shot" src={shot} alt={n.alt} width="824" height="480" loading="lazy" decoding="async" />
  </div>
</section>

<style>
  .native { padding-block: var(--section-pad); }
  .grid { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.15fr); gap: clamp(2rem, 5vw, 4rem); align-items: center; }
  @media (max-width: 860px) { .grid { grid-template-columns: 1fr; } }
  .kicker { display: flex; align-items: center; gap: 0.6rem; margin: 0 0 0.75rem; color: var(--faint); font-size: 0.85rem; letter-spacing: 0.04em; }
  .badge { padding: 0.15rem 0.6rem; border-radius: 999px; border: 1px solid rgb(255 159 10 / 0.5); color: #ffb340; background: rgb(255 159 10 / 0.08); font-size: 0.75rem; letter-spacing: 0; }
  h2 { margin: 0; }
  .lead { margin: 1rem 0 1.5rem; }
  .button {
    display: inline-block; padding: 0.7rem 1.3rem; border-radius: 999px; font-weight: 600; text-decoration: none;
    border: 1px solid rgb(255 255 255 / 0.18); color: inherit; background: rgb(255 255 255 / 0.04);
    transition: background 0.2s, border-color 0.2s;
  }
  .button:hover { background: rgb(255 255 255 / 0.09); border-color: rgb(255 255 255 / 0.3); }
  .button:focus-visible { outline: 2px solid #b9a8ff; outline-offset: 3px; }
  h3 { margin: 2rem 0 0.5rem; font-size: 1rem; }
  ul { margin: 0; padding-inline-start: 1.2rem; color: var(--faint); }
  li { margin: 0.25rem 0; }
  .small { color: var(--faint); font-size: 0.82rem; margin: 1.25rem 0 0; }
  /* the capture is the island over a transparent window: crop to the island */
  .shot { inline-size: 100%; block-size: auto; aspect-ratio: 824 / 270; object-fit: cover; object-position: top; border-radius: 1.25rem; }
</style>
