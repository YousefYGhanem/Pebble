<script lang="ts">
  // A card's lines with buttons (a pull request, a server). What cannot be taken back asks for a second press: the button
  // turns into "Sure?" while its fill runs out, then it is itself again.
  import type { Action } from '../../shared/extras'
  import type { Widget } from '../../shared/connectors'
  import Icon from './Icon.svelte'
  import { t, tOr } from '../i18n.svelte'

  let { w, act }: { w: Widget; act: (a: Action) => void } = $props()
  const ICON: Record<string, string> = { approve: 'check', merge: 'merge', rerun: 'history', stop: 'stop' }
  const SURE_MS = 3000
  let asking = $state(''), since = 0
  let timer: ReturnType<typeof setTimeout> | undefined
  const off = () => { clearTimeout(timer); asking = '' }
  $effect(() => () => clearTimeout(timer))

  function press(row: string, b: { id: string; sure?: boolean }) {
    const key = `${row}/${b.id}`
    if (b.sure && asking !== key) { clearTimeout(timer); asking = key; since = performance.now(); timer = setTimeout(off, SURE_MS); return }
    if (b.sure && performance.now() - since < 350) return // a double click is not a yes
    off()
    act({ do: 'widget.act', plugin: w.plugin, id: w.id, row, button: b.id })
  }
</script>

{#each w.rows ?? [] as r, i (r.id)}
  <div class="row tone-{r.tone ?? 'info'}" style:--i={i}>
    <i class="dot"></i>
    <button class="what" disabled={!r.link} title={r.link ? `${r.text}\n${t('i.common.open')}` : r.text} onclick={() => act({ do: 'widget.open', plugin: w.plugin, id: w.id, row: r.id })}>
      <span>{r.text}</span>{#if r.note}<small class="bad" role="alert">{r.note}</small>{:else if r.sub}<small>{r.sub}</small>{/if}
    </button>
    {#each r.buttons ?? [] as b (b.id)}
      {@const sure = asking === `${r.id}/${b.id}`}
      <button class="do do-{b.id}" class:sure disabled={!!r.busy} aria-busy={r.busy === b.id} aria-label="{sure ? t('i.act.sure') + ' ' : ''}{tOr(`i.act.${b.id}`, b.label)}: {r.text}" onclick={() => press(r.id, b)}>
        {#if r.busy === b.id}<span class="wait"><i></i><i></i><i></i></span>{:else}<Icon name={ICON[b.id] ?? 'play'} size={12} /><span>{sure ? t('i.act.sure') : tOr(`i.act.${b.id}`, b.label)}</span>{/if}
      </button>
    {/each}
  </div>
{/each}

<style>
  .row { display: flex; align-items: center; gap: 9px; width: 100%; min-width: 0; min-height: 36px; animation: up 0.24s cubic-bezier(.2, .8, .2, 1) backwards; animation-delay: calc(var(--i) * 30ms); }
  .dot { flex: none; width: 7px; height: 7px; border-radius: 50%; background: var(--tone); box-shadow: 0 0 8px color-mix(in srgb, var(--tone) 60%, transparent); }
  .tone-ok { --tone: var(--done); }
  .tone-info { --tone: var(--running); }
  .tone-warn { --tone: var(--question); }
  .tone-error { --tone: var(--error); }
  .what, .what:hover:not(:disabled) { flex: 1; min-width: 0; display: flex; flex-direction: column; align-items: stretch; padding: 2px 0; border-radius: var(--r-s); background: none; text-align: start; line-height: 1.3; }
  .what:dir(rtl) { text-align: right; } /* an English title stays next to its dot */
  .what:disabled { opacity: 1; }
  .what:active:not(:disabled) { transform: none; }
  .what span, .what small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .what:hover:not(:disabled) span { color: var(--accent-text); }
  .what small { color: var(--muted); font-size: 0.84em; }
  .what .bad { color: var(--error); white-space: normal; }
  .do { --c: var(--text); position: relative; flex: none; min-width: 84px; height: 28px; padding: 0 12px; display: inline-flex; align-items: center; justify-content: center; gap: 6px; overflow: hidden; font-size: 0.86em; background: var(--surface2); }
  .do-approve, .do-merge { --c: var(--done); }
  .do-stop { --c: var(--error); }
  .do :global(svg) { color: var(--c); }
  .do.sure, .do.sure:hover:not(:disabled) { background: color-mix(in srgb, var(--c) 14%, transparent); font-weight: 600; }
  .do.sure::before { content: ''; position: absolute; inset: 0; background: color-mix(in srgb, var(--c) 34%, transparent); transform-origin: left; animation: run-out 3s linear forwards; }
  .do.sure:dir(rtl)::before { transform-origin: right; }
  .do > * { position: relative; }
  .do > :global(svg) { position: relative; }
  .wait { display: flex; gap: 4px; }
  .wait i { width: 5px; height: 5px; border-radius: 50%; background: var(--c); animation: dot 1s infinite steps(5, jump-none); }
  .wait i:nth-child(2) { animation-delay: 0.15s; }
  .wait i:nth-child(3) { animation-delay: 0.3s; }
  @keyframes run-out { to { transform: scaleX(0); } }
  @keyframes up { from { opacity: 0; transform: translateY(5px); } }
  @keyframes dot { 0%, 100% { opacity: 0.3; } 50% { opacity: 1; } }
  @media (prefers-reduced-motion: reduce) { .row, .wait i, .do.sure::before { animation: none; } }
</style>
