<script lang="ts">
  // Next to the downloads: goes to the Pebble Native section (the Rust beta), not to a download.
  import { site } from '../lib/i18n.svelte'
  import StoreRow from './StoreRow.svelte'
  const n = $derived(site.c.hero.native)
</script>

<div class="duo cyan">
<a class="native" href="#native"><span class="words"><span>{n.label}</span><span class="sub">{n.sub}</span></span><span class="tag">{n.tag}</span></a>
<StoreRow soon />
</div>

<style>
  .native {
    display: flex; align-items: center; justify-content: space-between; gap: 0.6rem; block-size: 3.25rem; padding-inline: 1.2rem; border-radius: 999px;
    font-weight: 600; text-decoration: none; color: var(--text);
    border: 1px solid rgb(83 228 255 / 0.35); background: rgb(83 228 255 / 0.05);
    transition: background 0.2s, border-color 0.2s;
  }
  .native:hover { background: rgb(83 228 255 / 0.1); border-color: rgb(83 228 255 / 0.6); }
  .native:focus-visible { outline: 2px solid var(--cyan); outline-offset: 3px; }
  .words { display: flex; flex-direction: column; line-height: 1.15; }
  .sub { font-size: 0.72rem; font-weight: 500; color: var(--cyan); opacity: 0.85; }
  .tag { padding: 0.1rem 0.5rem; border-radius: 999px; font-size: 0.72rem; font-weight: 600; color: #ffb340; border: 1px solid rgb(255 159 10 / 0.5); background: rgb(255 159 10 / 0.08); }
</style>
