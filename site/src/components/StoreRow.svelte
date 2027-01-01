<script lang="ts">
  // The Microsoft Store, as a row inside a download button. `soon`: Pebble Native's, not there yet (no link).
  import { site } from '../lib/i18n.svelte'
  let { soon = false }: { soon?: boolean } = $props()
  // mode=direct opens the Store app's install window on Windows; elsewhere the web listing
  const URL = 'https://apps.microsoft.com/detail/9PJNR7CT4ZN7?mode=direct'
</script>

{#snippet bag()}
  <svg width="15" height="15" viewBox="0 0 16 16" aria-hidden="true">
    <path d="M5.5 4V2.6c0-.6.4-1 1-1h3c.6 0 1 .4 1 1V4" fill="none" stroke="currentColor" stroke-width="1.2" />
    <path d="M1.5 4h13v8.5a2 2 0 0 1-2 2h-9a2 2 0 0 1-2-2z" fill="currentColor" opacity="0.22" />
    <path d="M4.9 6h2.8v2.8H4.9z" fill="#f25022" /><path d="M8.3 6h2.8v2.8H8.3z" fill="#7fba00" />
    <path d="M4.9 9.4h2.8v2.8H4.9z" fill="#00a4ef" /><path d="M8.3 9.4h2.8v2.8H8.3z" fill="#ffb900" />
  </svg>
{/snippet}

{#if soon}
  <span class="row soon">{@render bag()}<span>{site.c.hero.native.store}</span><span class="when">{site.c.hero.native.soon}</span></span>
{:else}
  <a class="row" href={URL} target="_blank" rel="noopener">{@render bag()}<span>{site.c.hero.store}</span></a>
{/if}

<style>
  .row {
    display: flex; align-items: center; justify-content: center; gap: 0.5rem; min-block-size: 2.25rem; padding-inline: 1rem;
    border-radius: 0.8rem 0.8rem 1.6rem 1.6rem; margin-block-start: 0.2rem;
    font-size: 0.8rem; font-weight: 500; color: var(--muted); text-decoration: none; transition: background 0.2s, color 0.2s;
  }
  a.row:hover { background: rgb(255 255 255 / 0.06); color: var(--text); }
  a.row:focus-visible { outline: 2px solid var(--cyan); outline-offset: -2px; }
  .when { font-size: 0.72rem; color: var(--cyan); opacity: 0.85; }
  .when::before { content: '·'; margin-inline-end: 0.5rem; color: var(--faint); }
</style>
