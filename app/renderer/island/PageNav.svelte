<script lang="ts">
  // The page row at the top of the open island: an icon per page, the current one a pill with its name that slides along. One Tab stop (WAI-ARIA tabs):
  // the arrow keys, Home and End move between pages.
  import Icon from './Icon.svelte'
  import { PAGES, type Page } from './pages'
  import { t } from '../i18n.svelte'
  let { page = $bindable(), badges = {}, hidden = [], name = 'Pip' }: { page: Page; badges?: Partial<Record<Page, boolean>>; hidden?: string[]; name?: string } = $props()
  const label = (id: Page) => t(`i.page.${id}`, { pip: name })
  // the pages you keep (Settings → Island → Pages); the one you are on always shows
  const pages = $derived(PAGES.filter(p => !hidden.includes(p.id) || p.id === page))

  let nav: HTMLDivElement
  // where the pill is: under the page you are on
  let pill = $state({ x: 0, w: 0 })
  $effect(() => {
    void page, pages, name
    const place = () => { const on = nav.querySelector<HTMLElement>('.on'); if (on) pill = { x: on.offsetLeft, w: on.offsetWidth } }
    place()
    const watch = new ResizeObserver(place) // the font or the language changed
    watch.observe(nav.querySelector('.on')!)
    return () => watch.disconnect()
  })
  function key(e: KeyboardEvent) {
    const i = pages.findIndex(p => p.id === page), n = pages.length
    const rtl = getComputedStyle(nav).direction === 'rtl'
    const j = e.key === 'Home' ? 0 : e.key === 'End' ? n - 1
      : e.key === (rtl ? 'ArrowLeft' : 'ArrowRight') ? (i + 1) % n : e.key === (rtl ? 'ArrowRight' : 'ArrowLeft') ? (i - 1 + n) % n : -1
    if (j < 0) return
    e.preventDefault()
    page = pages[j]!.id
    nav.querySelectorAll('button')[j]?.focus()
  }
</script>

<div class="nav" role="tablist" aria-label={t('i.page.pages')} tabindex="-1" onkeydown={key} bind:this={nav}>
  <span class="pill" style:transform="translateX({pill.x}px)" style:width="{pill.w}px"></span>
  {#each pages as p (p.id)}
    <!-- three groups (Hick, Gestalt proximity): you and the agents · what you play and keep · your own things -->
    <button role="tab" aria-selected={p.id === page} tabindex={p.id === page ? 0 : -1} class:group={p.id === 'music' || p.id === 'notes'}
      aria-label={badges[p.id] ? `${label(p.id)} · ${t('i.page.attention')}` : label(p.id)} title={label(p.id)} class:on={p.id === page} onclick={e => { e.stopPropagation(); page = p.id }}>
      <Icon name={p.icon} size={15} />
      {#if p.id === page}<span>{label(p.id)}</span>{/if}
      {#if badges[p.id]}<i class="badge"></i>{/if}
    </button>
  {/each}
</div>

<style>
  .nav { position: relative; display: flex; align-items: center; gap: 4px; padding: 12px 84px 2px 16px; } /* 84 px: Pip's corner (on the right, also in Arabic) */
  .pill { position: absolute; left: 0; top: 12px; height: 30px; border-radius: var(--r-pill); background: var(--surface3); transition: transform 0.38s cubic-bezier(.2, .8, .2, 1), width 0.38s cubic-bezier(.2, .8, .2, 1); }
  :global(.reduced) .pill { transition: none; }
  button { position: relative; min-width: 34px; height: 30px; padding: 0 8px; display: inline-flex; align-items: center; justify-content: center; gap: 6px;
    background: none; color: var(--muted); border-radius: var(--r-pill); }
  button:hover { color: var(--text); background: var(--surface1); }
  button.group { margin-inline-start: 12px; }
  button.on, button.on:hover { color: var(--text); background: none; padding: 0 14px 0 12px; font-size: 0.92em; font-weight: 600; }
  .badge { position: absolute; top: 4px; right: 6px; width: 6px; height: 6px; border-radius: 50%; background: var(--question); }
</style>
