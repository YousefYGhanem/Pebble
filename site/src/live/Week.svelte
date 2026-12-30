<script lang="ts">
  import type { Feature } from '../../content/types'
  import { ticker } from './ticker.svelte'

  // The last seven days, as on the History page: the bars change height as the view goes from tasks to time to cost.
  // The digits are an example (chips: tasks, time, cost, with their totals; title; the days' names).
  let { f }: { f: Feature } = $props()
  const BARS = { tasks: [3, 7, 12, 0, 4, 9, 6], time: [1900, 5200, 11800, 0, 3100, 7400, 5400], cost: [1.1, 4.2, 9.8, 0, 2.4, 6.1, 3.2] }
  type By = keyof typeof BARS
  const chip = $derived(Object.fromEntries((f.chips ?? []).map(c => [c.id, c])))
  const VIEWS: By[] = ['tasks', 'time', 'cost']
  const tick = ticker(2600)
  const by = $derived(VIEWS[tick.n % VIEWS.length]!)
  const most = $derived(Math.max(...BARS[by]))
  const days = $derived((chip.days?.label ?? '').split(' '))
</script>

<div class="week" use:tick.watch>
  <div class="top">
    <div><small>{chip.title?.label}</small><strong>{chip[by]?.sub}</strong></div>
    <div class="seg">
      {#each VIEWS as v, i (v)}<button type="button" class:on={v === by} aria-pressed={v === by} onclick={() => (tick.n = i)}>{chip[v]?.label}</button>{/each}
    </div>
  </div>
  <div class="bars" aria-hidden="true">
    {#each BARS[by] as n, i (i)}
      <span class="day" class:today={i === 6}><span class="col"><i class:none={!n} style:--h={n / most} style:--i={i}></i></span><small>{days[i]}</small></span>
    {/each}
  </div>
</div>

<style>
  .week {
    display: grid; gap: 1.4rem; padding: 1.2rem 1.3rem; border-radius: 1.6rem;
    background: radial-gradient(18rem 12rem at 88% 0%, rgb(59 130 246 / 0.22), transparent 70%), linear-gradient(180deg, #17161f, #0c0b11);
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.07), 0 18px 50px -12px rgb(0 0 0 / 0.8);
  }
  .top { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: flex-start; gap: 0.8rem; }
  .top > div:first-child { display: grid; }
  small { color: var(--muted); font-size: 0.8rem; }
  strong { font-size: 2.3rem; line-height: 1.15; font-weight: 650; letter-spacing: -0.03em; font-variant-numeric: tabular-nums; }
  :global(:lang(ar)) strong { letter-spacing: 0; }
  .seg { display: flex; gap: 0.15rem; padding: 0.2rem; border-radius: 999px; background: rgb(255 255 255 / 0.05); }
  button { font: inherit; font-size: 0.85rem; min-block-size: 1.8rem; padding: 0.2rem 0.85rem; border: 0; border-radius: 999px; background: none; color: var(--muted); cursor: pointer; transition: background 0.3s, color 0.3s; }
  button.on { background: rgb(255 255 255 / 0.12); color: #fff; }
  button:focus-visible { outline: 2px solid var(--lavender); outline-offset: 2px; }
  .bars { display: flex; }
  .day { flex: 1; min-inline-size: 0; display: grid; justify-items: center; gap: 0.4rem; }
  .day small { font-size: clamp(0.62rem, 2.4vw, 0.8rem); }
  .today small { color: #fff; }
  .col { display: flex; align-items: flex-end; inline-size: min(1.9rem, 70%); block-size: 8rem; }
  .col i { inline-size: 100%; block-size: calc(var(--h) * 100%); border-radius: 0.55rem 0.55rem 0.2rem 0.2rem; background: rgb(59 130 246 / 0.45); transition: block-size 0.8s var(--spring) calc(var(--i) * 35ms); }
  .today i { background: #3b82f6; box-shadow: 0 0 22px rgb(59 130 246 / 0.5); }
  .col i.none { block-size: 4px; background: rgb(255 255 255 / 0.12); }
</style>
