<script lang="ts">
  // Next to the downloads: goes to the Pebble Native section (the experimental Rust build), not to a download.
  import { site } from '../lib/i18n.svelte'
  const n = $derived(site.c.hero.native)
</script>

<a class="native" href="#native"><span class="words"><span>{n.label}</span><span class="sub">{n.sub}</span></span><span class="tag">{n.tag}</span></a>

<style>
  .native {
    display: inline-flex; align-items: center; gap: 0.6rem; block-size: 3.25rem; padding-inline: 1.2rem; border-radius: 999px;
    font-weight: 600; text-decoration: none; color: var(--text);
    border: 1px solid rgb(83 228 255 / 0.35); background: rgb(83 228 255 / 0.05);
    transition: transform 0.3s var(--spring), background 0.2s, border-color 0.2s;
  }
  .native:hover { transform: translateY(-2px); background: rgb(83 228 255 / 0.1); border-color: rgb(83 228 255 / 0.6); }
  .native:focus-visible { outline: 2px solid var(--cyan); outline-offset: 3px; }
  .words { display: flex; flex-direction: column; line-height: 1.15; }
  .sub { font-size: 0.72rem; font-weight: 500; color: var(--cyan); opacity: 0.85; }
  .tag { padding: 0.1rem 0.5rem; border-radius: 999px; font-size: 0.72rem; font-weight: 600; color: #ffb340; border: 1px solid rgb(255 159 10 / 0.5); background: rgb(255 159 10 / 0.08); }
  @media (prefers-reduced-motion: reduce) { .native:hover { transform: none; } }
</style>
