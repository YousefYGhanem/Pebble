<script lang="ts">
  // Focus: a timer. Pick a length, start; the island keeps it as a ring around Pip (animation #18) and chimes at the end.
  // Sixty marks go out one by one; a stone joins the pile for each round you finish.
  import { focusLeft, type Action, type FocusDone, type FocusTimer } from '../../shared/extras'
  import { clock } from './pages'
  import { t } from '../i18n.svelte'

  let { focus, done, sound = 'off', now, act }: { focus: FocusTimer | null; done: FocusDone | null; sound?: 'off' | 'rain' | 'deep' | 'waves'; now: number; act: (a: Action) => void } = $props()
  // a round just ended (within half an hour): offer a short break, or another round (Pomodoro: work, then rest)
  const next = $derived(!focus && done && now - done.at < 30 * 60_000 ? done : null)
  // rounds of four (Pomodoro): which one this is, and after the fourth a long break
  const ROUNDS = 4
  const doneToday = $derived(done && done.day === `${new Date(now).getFullYear()}-${new Date(now).getMonth() + 1}-${new Date(now).getDate()}` ? done.today : 0)
  const inCycle = $derived(doneToday % ROUNDS) // rounds finished in this cycle
  const longBreakDue = $derived(!!next && !next.wasBreak && doneToday > 0 && doneToday % ROUNDS === 0)
  const start = (seconds: number, isBreak = false) => act({ do: 'focus.start', seconds, break: isBreak || undefined })
  const PRESETS = [5, 15, 25, 45, 60]
  let minutes = $state(25)
  const left = $derived(focus ? focusLeft(focus, now) : minutes * 60)
  const lit = $derived(focus ? Math.ceil((left / focus.seconds) * 60) : 60)
  // the pile, from the bottom up: [middle, height, half width, half height]
  const STONES = [[46, 54, 42, 11], [49, 35, 31, 9.5], [46, 18.5, 21, 7.5], [48, 5.5, 12, 5]] as const
</script>

<div class="page">
  <div class="focus">
    <div class="dial">
      <svg viewBox="0 0 160 160" aria-hidden="true">
        {#each Array(60) as _, i (i)}<line x1="80" x2="80" y1="5" y2="16" transform="rotate({i * 6} 80 80)" class:lit={i < lit} class:head={!!focus && i === lit - 1} />{/each}
      </svg>
      <span class="time" class:long={left >= 3600}>{clock(left * 1000)}</span>
    </div>
    <div class="side">
      {#if next}
        <div class="title">{next.wasBreak ? t('i.focus.breakOver') : t('i.focus.roundDone')}</div>
        {#if next.today}<div class="muted">{t('i.focus.today', { n: next.today })}</div>{/if}
        <div class="row">
          <button class="likely" onclick={() => start(next.round)}>{t('i.focus.another', { n: Math.round(next.round / 60) })}</button>
          {#if !next.wasBreak}<button onclick={() => start((longBreakDue ? 15 : 5) * 60, true)}>{t(longBreakDue ? 'i.focus.longBreak' : 'i.focus.break')}</button>{/if}
        </div>
      {:else if !focus}
        <div class="presets">
          {#each PRESETS as p (p)}<button class:on={minutes === p} onclick={() => (minutes = p)}>{t('i.focus.min', { n: p })}</button>{/each}
        </div>
        <label class="custom muted">{t('i.focus.or')} <input class="field" type="number" min="1" max="600" bind:value={minutes} aria-label={t('i.focus.minutes')} /> {t('i.focus.minutes')}</label>
        <button class="likely start" disabled={!(minutes >= 1)} onclick={() => start(Math.round(minutes * 60))}>{t('i.focus.startFor', { n: minutes })}</button>
      {:else}
        <div class="title">{focus.break ? t('i.focus.onBreak') : focus.left !== undefined ? t('i.focus.paused') : t('i.focus.roundOf', { n: inCycle + 1, total: ROUNDS })}</div>
        {#if !focus.break}
          <!-- the cycle: a stone for each finished round, this round's one waiting on top -->
          <svg class="stones" viewBox="0 0 96 66" aria-hidden="true">
            {#each STONES as [cx, cy, rx, ry], i (i)}<ellipse {cx} {cy} {rx} {ry} class:full={i < inCycle} class:odd={i % 2} class:next={i === inCycle} />{/each}
          </svg>
        {/if}
        <div class="row">
          {#if focus.left !== undefined}<button class="likely" onclick={() => act({ do: 'focus.resume' })}>{t('i.common.resume')}</button>
          {:else}<button onclick={() => act({ do: 'focus.pause' })}>{t('i.common.pause')}</button>{/if}
          <button class="ghost" onclick={() => act({ do: 'focus.stop' })}>{t('i.common.stop')}</button>
        </div>
      {/if}
      <!-- a sound while the round runs (made by Pebble; it stops on breaks) -->
      <div class="sounds" role="group" aria-label={t('i.focus.sound')}>
        <span class="muted">{t('i.focus.sound')}</span>
        {#each ['off', 'rain', 'deep', 'waves'] as const as k}<button class:on={sound === k} aria-pressed={sound === k} onclick={() => act({ do: 'focus.sound', sound: k })}>{t(`i.focus.sound.${k}`)}</button>{/each}
      </div>
    </div>
  </div>
</div>

<style>
  .sounds { display: flex; align-items: center; gap: 4px; margin-top: 8px; font-size: 0.82em; }
  .sounds .muted { margin-inline-end: 4px; }
  .sounds button { padding: 2px 10px; background: none; color: var(--muted); }
  .presets button, .row button:not(:global(.likely)) { box-shadow: var(--edge); }
  .sounds button.on { background: var(--sheet) var(--surface1); box-shadow: var(--edge), var(--lift); color: var(--text); }
  .stones { width: 108px; height: 74px; overflow: visible; }
  .stones ellipse { fill: none; stroke: color-mix(in srgb, var(--text) 26%, transparent); stroke-width: 1.3; stroke-dasharray: 3 3; }
  .stones .next { stroke: var(--accent-text); }
  .stones .full { fill: color-mix(in srgb, var(--accent) 60%, var(--text)); stroke: none; animation: settle 0.5s var(--spring) backwards; }
  .stones .full.odd { fill: color-mix(in srgb, var(--accent) 36%, var(--text)); }
  @keyframes settle { from { transform: translateY(-14px); opacity: 0; } }
  .title { font: 600 1.45em/1.15 'Segoe UI Variable Display', var(--font); padding-inline-end: 50px; }
  .focus { display: flex; gap: 30px; align-items: center; padding: 14px 10px 14px; }
  .dial { position: relative; width: 168px; height: 168px; flex: none; display: grid; place-items: center; }
  .dial svg { position: absolute; inset: 0; }
  .dial line { stroke: var(--surface3); stroke-width: 2.6; stroke-linecap: round; transition: stroke 0.4s; }
  .dial .lit { stroke: var(--accent-text); }
  .dial .head { stroke: var(--text); stroke-width: 4; }
  .time { font-variant-numeric: tabular-nums; font: 600 3em/1 'Segoe UI Variable Display', var(--font); letter-spacing: -0.03em; font-variant-numeric: tabular-nums; }
  .time.long { font-size: 2.2em; }
  .side { display: flex; flex-direction: column; gap: 10px; align-items: flex-start; }
  .presets { display: flex; flex-wrap: wrap; gap: 6px; }
  .presets .on { background: var(--accent); color: var(--on-accent); box-shadow: var(--raise); }
  .custom input { width: 60px; padding: 3px 6px; }
  .row { display: flex; gap: 8px; }
  .start { min-width: 120px; }
</style>
