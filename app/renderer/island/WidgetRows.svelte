<script lang="ts">
  // A card's lines with buttons (a pull request, a server). What cannot be taken back asks for a second press: the button
  // turns into "Sure?" while its fill runs out, then it is itself again.
  import type { Action } from '../../shared/extras'
  import type { Widget } from '../../shared/connectors'
  import Icon from './Icon.svelte'
  import { fold } from '../motion'
  import { t, tOr } from '../i18n.svelte'

  let { w, act }: { w: Widget; act: (a: Action) => void } = $props()
  const ICON: Record<string, string> = { approve: 'check', merge: 'merge', rerun: 'history', stop: 'stop' }
  const SURE_MS = 3000
  let asking = $state(''), since = 0
  let timer: ReturnType<typeof setTimeout> | undefined
  const off = () => { clearTimeout(timer); asking = '' }
  $effect(() => () => clearTimeout(timer))
  // what just worked shows a tick for a moment (and in a row that leaves with it: motion.ts)
  let did = $state<Record<string, boolean>>({})
  let busy: Record<string, string> = {}
  $effect(() => {
    const now: Record<string, string> = {}
    for (const r of w.rows ?? []) {
      if (r.busy) now[r.id] = r.busy
      else if (busy[r.id] && !r.note) { const key = `${r.id}/${busy[r.id]}`; did[key] = true; setTimeout(() => delete did[key], 1100) }
    }
    busy = now
  })

  function press(row: string, b: { id: string; sure?: boolean }) {
    const key = `${row}/${b.id}`
    if (b.sure && asking !== key) { clearTimeout(timer); asking = key; since = performance.now(); timer = setTimeout(off, SURE_MS); return }
    if (b.sure && performance.now() - since < 350) return // a double click is not a yes
    off()
    act({ do: 'widget.act', plugin: w.plugin, id: w.id, row, button: b.id })
  }
</script>

{#each w.rows ?? [] as r, i (r.id)}
  <div class="row tone-{r.tone ?? 'info'}" style:--i={i} in:fold out:fold>
    <i class="dot"></i>
    <button class="what" disabled={!r.link} title={r.link ? `${r.text}\n${t('i.common.open')}` : r.text} onclick={() => act({ do: 'widget.open', plugin: w.plugin, id: w.id, row: r.id })}>
      <span>{r.text}</span>{#if r.note}<small class="bad" role="alert">{r.note}</small>{:else if r.sub}<small>{r.sub}</small>{/if}
    </button>
    {#each r.buttons ?? [] as b (b.id)}
      {@const sure = asking === `${r.id}/${b.id}`}
      {@const done = !!did[`${r.id}/${b.id}`]}
      <button class="do do-{b.id}" class:sure class:finished={done} disabled={!!r.busy || done} aria-busy={r.busy === b.id} aria-label="{sure ? t('i.act.sure') + ' ' : ''}{tOr(`i.act.${b.id}`, b.label)}: {r.text}" onclick={() => press(r.id, b)}>
        <!-- all three share the button's place, so it never changes size -->
        <span class="lab"><Icon name={ICON[b.id] ?? 'play'} size={12} /><span>{sure ? t('i.act.sure') : tOr(`i.act.${b.id}`, b.label)}</span></span><i class="spin"></i><span class="okay"><Icon name="check" size={14} /></span>
      </button>
    {/each}
  </div>
{/each}

<style>
  .row { display: flex; align-items: center; gap: 11px; width: 100%; min-width: 0; min-height: 36px; animation: up var(--fast) var(--ease) backwards; animation-delay: calc(var(--i) * 30ms); }
  .dot { flex: none; width: 7px; height: 7px; border-radius: 50%; background: var(--tone); box-shadow: 0 0 0 3px color-mix(in srgb, var(--tone) 18%, transparent); margin-inline-start: 3px; }
  .row + .row { border-top: 0.5px solid var(--stroke); }
  .tone-ok { --tone: var(--done); }
  .tone-info { --tone: var(--running); }
  .tone-warn { --tone: var(--question); }
  .tone-error { --tone: var(--error); }
  .what, .what:hover:not(:disabled) { flex: 1; min-width: 0; display: flex; flex-direction: column; align-items: stretch; padding: 2px 0; border-radius: var(--r-s); background: none; text-align: start; line-height: 1.3; }
  .what:dir(rtl) { text-align: right; } /* an English title stays next to its dot */
  .what:disabled { opacity: 1; }
  .what:active:not(:disabled) { scale: none; }
  .what span, .what small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .what:hover:not(:disabled) span { color: var(--accent-text); }
  .what small { color: var(--muted); font-size: 0.84em; }
  .what .bad { color: var(--error); white-space: normal; }
  .do { --c: var(--text); position: relative; flex: none; min-width: 84px; height: 28px; padding: 0 12px; display: inline-flex; align-items: center; justify-content: center; gap: 6px; overflow: hidden; font-size: 0.86em; background: var(--surface2); box-shadow: var(--edge); }
  .do:disabled { opacity: 1; }
  .do:disabled:not([aria-busy='true'], .finished) { opacity: 0.45; }
  .do-approve, .do-merge { --c: var(--done); }
  .do-stop { --c: var(--error); }
  .lab { display: inline-flex; align-items: center; gap: 6px; }
  .do :global(svg) { color: var(--c); }
  .do.sure, .do.sure:hover:not(:disabled) { background: color-mix(in srgb, var(--c) 14%, transparent); font-weight: 600; }
  .do.sure::before { content: ''; position: absolute; inset: 0; background: color-mix(in srgb, var(--c) 34%, transparent); transform-origin: left; animation: run-out 3s linear forwards; }
  .do.sure:dir(rtl)::before { transform-origin: right; }
  .do > * { position: relative; }
  .lab, .spin, .okay { transition: opacity 200ms ease-in-out, scale 200ms ease-in-out, filter 200ms ease-in-out; }
  .do > .spin, .do > .okay { position: absolute; }
  .okay { display: grid; }
  .do .okay :global(svg) { color: var(--done); }
  .spin { width: 13px; height: 13px; border-radius: 50%; border: 2px solid var(--surface3); border-top-color: var(--c); }
  [aria-busy='true'] .spin { animation: spin 0.9s steps(18) infinite; }
  .do:not([aria-busy='true']) .spin, :global(.gone) .spin, .do:not(.finished) .okay, [aria-busy='true'] .lab, .finished .lab { opacity: 0; scale: 0.6; filter: blur(2px); }
  :global(.gone) [aria-busy='true'] .okay { opacity: 1; scale: none; filter: none; }
  @keyframes run-out { to { transform: scaleX(0); } }
  @keyframes up { from { opacity: 0; transform: translateY(5px); } }
  @keyframes spin { to { rotate: 360deg; } }
  @media (prefers-reduced-motion: reduce) { .row, .do.sure::before { animation: none; } }
</style>
