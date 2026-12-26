<script lang="ts">
  // The last seven days with your agents: a bar a day, the total in large digits, and each agent's part. A day you point
  // at (or tab to) takes the digits over, so there is no tooltip to chase.
  import { AGENT_NAMES, type Agent } from '../../shared/state'
  import { costOf, weekOf, type Day, type Days } from '../../shared/today'
  import Num from './Num.svelte'
  import { pill } from '../pill'
  import { locale, t } from '../i18n.svelte'

  let { days, now }: { days: Days; now: number } = $props()
  type By = 'tasks' | 'time' | 'cost'
  let by = $state<By>('tasks')
  const week = $derived(weekOf(days, now))
  const priced = $derived(week.some(d => costOf(d.day) > 0))
  let over = $state(-1)

  const part = (a: { tasks: number; seconds: number; cost?: number }) => (by === 'tasks' ? a.tasks : by === 'time' ? a.seconds : a.cost ?? 0)
  const of = (d: Day) => (by === 'tasks' ? d.tasks : by === 'time' ? d.seconds : costOf(d))
  const most = $derived(Math.max(...week.map(d => of(d.day))))
  const total = $derived(week.reduce((n, d) => n + of(d.day), 0))
  const say = (n: number, what: By = by) => what === 'tasks' ? n.toLocaleString(locale())
    : what === 'time' ? (n >= 3600 ? t('i.day.h', { h: Math.floor(n / 3600), m: Math.floor((n % 3600) / 60) }) : t('i.day.m', { m: n ? Math.max(1, Math.round(n / 60)) : 0 }))
    : new Intl.NumberFormat(locale(), { style: 'currency', currency: 'USD', maximumFractionDigits: n >= 100 ? 0 : 2 }).format(n)
  const name = (at: number, weekday: 'short' | 'long') => new Date(at).toLocaleDateString(locale(), { weekday })
  const title = $derived(over < 0 ? t('i.week.title') : over === 6 ? t('i.week.today') : name(week[over]!.at, 'long'))
  // each agent's part of what the digits show, the largest first
  const agents = $derived.by(() => {
    const sum = new Map<string, number>()
    for (const d of over < 0 ? week : [week[over]!]) for (const [a, x] of Object.entries(d.day.agents)) sum.set(a, (sum.get(a) ?? 0) + part(x!))
    return [...sum].filter(([, n]) => n > 0).sort((a, b) => b[1] - a[1])
  })
</script>

<section class="week" aria-label={t('i.week.title')}>
  <div class="sum">
    <span class="muted">{title}</span>
    <b class="big"><Num text={say(over < 0 ? total : of(week[over]!.day))} /></b>
    {#each agents.slice(0, 3) as [a, n] (a)}<span class="agent"><span>{AGENT_NAMES[a as Agent]}</span><Num text={say(n)} /></span>{/each}
  </div>
  <div class="chart">
    <div class="seg" use:pill role="group" aria-label={t('i.week.by')}>
      {#each priced ? ['tasks', 'time', 'cost'] as const : ['tasks', 'time'] as const as b (b)}<button class:on={by === b} aria-pressed={by === b} title={b === 'cost' ? t('i.week.estimate') : undefined} onclick={() => (by = b)}>{t(`i.week.${b}`)}</button>{/each}
    </div>
    <div class="bars" role="group" onpointerleave={() => (over = -1)}>
      {#each week as d, i (d.day.day)}
        {@const n = of(d.day)}
        <button class="bar" class:today={i === 6} class:on={over === i} class:none={!n} style:--i={i} style:--h={most ? n / most : 0}
          aria-label="{name(d.at, 'long')}: {t('i.day.done', { n: d.day.tasks })}, {say(d.day.seconds, 'time')}{costOf(d.day) ? `, ${say(costOf(d.day), 'cost')}` : ''}"
          onpointerenter={() => (over = i)} onfocus={() => (over = i)} onblur={() => (over = -1)} onclick={() => (over = i)}><span class="col"><i></i></span><small>{name(d.at, 'short')}</small></button>
      {/each}
    </div>
  </div>
</section>
{#if by === 'cost'}<div class="note muted">{t('i.week.estimate')}</div>{/if}

<style>
  .week { display: grid; grid-template-columns: 170px 1fr; gap: 18px; align-items: stretch; }
  .sum { display: flex; flex-direction: column; align-items: flex-start; min-width: 0; font-size: 0.88em; }
  .big { font-family: 'Segoe UI Variable Display', var(--font); font-size: 2.7em; line-height: 1.1; font-weight: 600; letter-spacing: -0.035em; white-space: nowrap; font-variant-numeric: tabular-nums; margin-bottom: 6px; }
  .agent { display: flex; justify-content: space-between; gap: 10px; width: 100%; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .agent span { color: var(--muted); overflow: hidden; text-overflow: ellipsis; }
  .chart { display: flex; flex-direction: column; gap: 6px; min-width: 0; }
  .chart > .seg { align-self: flex-end; }
  .bars { display: flex; }
  .bar, .bar:hover:not(:disabled) { flex: 1; display: flex; flex-direction: column; align-items: center; gap: 5px; padding: 0; border-radius: var(--r-s); background: none; }
  .bar:active:not(:disabled) { scale: none; }
  .bar small { font-size: 0.8em; color: var(--muted); }
  .bar.on small, .bar.today small { color: var(--text); }
  .col { display: flex; align-items: flex-end; width: 24px; height: 84px; }
  .col i { width: 100%; height: max(4px, calc(var(--h) * 100%)); border-radius: 8px 8px 4px 4px; background: linear-gradient(color-mix(in srgb, var(--running) 66%, var(--background)), color-mix(in srgb, var(--running) 34%, var(--background))); box-shadow: var(--edge); transition: height var(--slow) var(--ease) calc(var(--i) * 22ms); transform-origin: bottom; animation: rise 0.5s var(--ease) backwards; animation-delay: calc(var(--i) * 28ms); }
  .today .col i { background: linear-gradient(color-mix(in srgb, var(--running) 84%, var(--text)), var(--running)); box-shadow: inset 0 1px 0 #ffffff59, 0 4px 14px -2px color-mix(in srgb, var(--running) 50%, transparent); }
  .on .col i { background: color-mix(in srgb, var(--running) 70%, var(--text)); }
  .none .col i { height: 4px; border-radius: 2px; background: var(--surface3); box-shadow: none; }
  .note { font-size: 0.8em; text-align: end; margin-top: -4px; }
  @keyframes rise { from { transform: scaleY(0.04); opacity: 0; } }
  @media (prefers-reduced-motion: reduce) { .col i { animation: none; transition: none; } }
</style>
