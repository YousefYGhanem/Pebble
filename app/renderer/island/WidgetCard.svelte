<script lang="ts">
  // A connector's card (Home and the Widgets page): title, value, a few lines; a click opens its link.
  import type { Widget } from '../../shared/connectors'
  import type { Action } from '../../shared/extras'
  import Icon from './Icon.svelte'
  import WidgetRows from './WidgetRows.svelte'
  import { t } from '../i18n.svelte'
  let { w, onopen, act }: { w: Widget; onopen: () => void; act: (a: Action) => void } = $props()
  const emoji = $derived(w.icon && !/^[a-z-]+$/.test(w.icon)) // "⚽" is drawn as text, "agents" as a line icon
</script>

{#snippet head()}
  <span class="label">{#if emoji}<span>{w.icon}</span>{:else if w.icon}<Icon name={w.icon} size={13} />{/if}{w.title ?? w.plugin}{#if w.link}<span class="go"><Icon name="jump" size={11} /></span>{/if}</span>
  <span class="value">{w.text}</span>
  {#each w.lines ?? [] as l, i (i)}<span class="line">{l}</span>{/each}
{/snippet}

{#if w.rows?.length}
  <!-- with buttons: across the page, what it is on the left and its rows beside it -->
  <div class="card wide tone-{w.tone ?? 'info'}">
    <button class="head" onclick={onopen} disabled={!w.link} title={w.link ? t('i.common.open') : undefined}>{@render head()}</button>
    <div class="rows"><WidgetRows {w} {act} /></div>
  </div>
{:else}
  <button class="card tone-{w.tone ?? 'info'}" onclick={onopen} disabled={!w.link} title={w.link ? t('i.common.open') : undefined}>{@render head()}</button>
{/if}

<style>
  .card { display: flex; flex-direction: column; align-items: flex-start; gap: 3px; text-align: start; min-height: 84px; padding: 10px 12px; border-radius: 16px; background: var(--surface1); border-inline-start: 3px solid var(--tone, transparent); min-width: 0; }
  .wide { grid-column: 1 / -1; display: grid; grid-template-columns: minmax(0, 150px) minmax(0, 1fr); gap: 14px; }
  .head, .head:hover:not(:disabled) { display: flex; flex-direction: column; align-items: flex-start; align-self: start; gap: 3px; width: 100%; min-width: 0; padding: 0; border-radius: var(--r-s); background: none; text-align: start; }
  .head:disabled { opacity: 1; }
  .rows { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .card:disabled { cursor: default; opacity: 1; }
  .card:not(:disabled):hover { background: var(--surface2); }
  .tone-ok { --tone: var(--done); }
  .tone-warn { --tone: var(--question); }
  .tone-error { --tone: var(--error); }
  .label { display: flex; align-items: center; gap: 6px; width: 100%; color: var(--muted); font-size: 0.85em; }
  .go { margin-inline-start: auto; opacity: 0.7; }
  .value { font-weight: 600; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .line { font-size: 0.84em; color: var(--muted); max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
