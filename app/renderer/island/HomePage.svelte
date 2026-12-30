<script lang="ts">
  // Home: the time, a picture for the weather, the music, your agents and the focus timer (a click goes to its page), your
  // day as one line, then quietly the rest: other connectors, what was done today, batteries, and quick controls.
  import type { Action, ExtrasState } from '../../shared/extras'
  import { BATTERY_LOW, focusLeft, todayProgress } from '../../shared/extras'
  import type { Session } from '../../shared/state'
  import Icon from './Icon.svelte'
  import { pill } from '../pill'
  import { clock, detailText, hhmm, type Page } from './pages'
  import Num from './Num.svelte'
  import Swap from './Swap.svelte'
  import WeatherArt from './WeatherArt.svelte'
  import type { Widget } from '../../shared/connectors'
  import { locale, t } from '../i18n.svelte'
  import { AGENT_NAMES, type Agent } from '../../shared/state'
  import type { Usage } from '../../shared/ipc'
  import { dayLine, daysAt, spentOf, usageNow, type DayMark, type Days, type Spent } from '../../shared/today'

  let { sessions, extras, widgets = [], day, usage = {}, update = null, now, act, go }: { usage?: Partial<Record<Agent, Usage>>; sessions: Session[]; extras: ExtrasState; widgets?: Widget[]; day: Days; update?: string | null; now: number; act: (a: Action) => void; go: (p: Page) => void } = $props()
  // what your agents did today (yesterday's, until today has something)
  const days = $derived(daysAt(day, now))
  const todos = $derived(todayProgress(extras.todos, now))
  const shownDay = $derived(days.today.tasks || Object.values(days.today.spent).some(x => spentOf(x!) > 0) ? { d: days.today, label: t('i.day.today') } : days.yesterday ? { d: days.yesterday, label: t('i.day.yesterday') } : null)
  const span = (s: number) => s >= 3600 ? t('i.day.h', { h: Math.floor(s / 3600), m: Math.round((s % 3600) / 60) }) : t('i.day.m', { m: Math.max(1, Math.round(s / 60)) })
  const compact = (n: number) => n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : n >= 1e3 ? `${Math.round(n / 1e3)}k` : String(n)
  const spentLine = (a: string, s: Spent) => s.unit === '%' ? t('i.day.week', { agent: AGENT_NAMES[a as Agent], n: Math.round(spentOf(s)) }) : t('i.day.tokens', { agent: AGENT_NAMES[a as Agent], n: compact(spentOf(s)) })
  const weather = $derived(widgets.find(w => w.plugin === 'weather' && w.kind === 'card'))
  const events = $derived(widgets.flatMap(w => w.events ?? []))
  const line = $derived(dayLine({ now, todos: extras.todos, focus: extras.focus, prayer: extras.prayer, timers: extras.timers, events }))
  // the connectors that are not a picture or on the day line already
  const others = $derived(widgets.filter(w => w.kind === 'card' && w !== weather && !w.events?.length).slice(0, 5))
  const place = (at: number) => `${((at - line.from) / (line.to - line.from)) * 100}%`
  const nameOf = (m: DayMark) => m.kind === 'prayer' ? t(`prayer.${m.text}`) : m.kind === 'focus' ? t('i.page.focus') : m.text || t('i.timer.name')
  // "in 24 minutes" in your language; further away, the time says more
  const until = (at: number) => { const m = Math.max(1, Math.round((at - now) / 60000)); return m < 90 ? new Intl.RelativeTimeFormat(locale(), { style: 'short' }).format(m, 'minute') : hhmm(at) }
  // an hour under the line every two hours (every three on a long day)
  const hours = $derived.by(() => {
    const step = (line.to - line.from > 14 * 3_600_000 ? 3 : 2) * 3_600_000
    return Array.from({ length: Math.floor((line.to - line.from) / step) + 1 }, (_, i) => line.from + i * step)
  })
  const hourOf = (at: number) => new Intl.DateTimeFormat(locale(), { hour: 'numeric' }).formatToParts(at).find(p => p.type === 'hour')?.value ?? ''
  // the big clock: the digits large, AM/PM small
  const time = $derived(new Intl.DateTimeFormat(locale(), { hour: 'numeric', minute: '2-digit' }).formatToParts(now))
  const date = $derived(new Date(now))
  const busy = $derived(sessions.filter(s => s.status === 'running' || s.status === 'question'))
  const lead = $derived(busy[0] ?? sessions[0])
  const limits = $derived(usageNow(usage[lead?.agent ?? 'claude'] ?? {}, now))
  const ring = (n: number | undefined) => `${Math.min(100, n ?? 0)} 100`
  const r = $derived(extras.radios)
  const ICON = { mouse: 'mouse', keyboard: 'keyboard', headset: 'headset', controller: 'gamepad', device: 'battery' } as const
</script>

<div class="page home">
  <div class="top">
    <div class="when">
      <div class="big">{#each time as p, i (i)}{#if p.type === 'dayPeriod'}<small>{p.value}</small>{:else if p.type === 'hour' || p.type === 'minute'}<Num text={p.value} />{:else if p.value.trim()}{p.value}{/if}{/each}</div>
      <div class="muted">{date.toLocaleDateString(locale(), { weekday: 'long', day: 'numeric', month: 'long' })}</div>
      {#if update}<button class="likely update" onclick={() => act({ do: 'update.install' })}><Icon name="download" size={13} />{t('i.home.update', { version: update })}</button>{/if}
    </div>

    {#if weather}
      <button class="pic weather" title={weather.link ? t('i.common.open') : undefined} disabled={!weather.link} onclick={() => act({ do: 'widget.open', plugin: weather.plugin, id: weather.id })}>
        <WeatherArt icon={weather.icon ?? ''} />
        <b class="temp">{weather.text}</b><span>{weather.lines?.[0] ?? weather.title}</span>
      </button>
    {/if}

    <div class="picwrap">
      <button class="pic music" class:art={!!extras.media && !!extras.art} onclick={() => go('music')} aria-label={extras.media ? `${t('i.home.openMusic')}: ${extras.media.title}` : undefined}>
        {#if extras.media && extras.art}<img src={extras.art} alt="" />{:else}<i class="glyph"><Icon name="music" size={26} /></i>{/if}
        {#if extras.media}<b>{extras.media.title}</b><span>{extras.media.artist}</span>{:else}<b>{t('i.page.music')}</b><span>{t('i.home.nothingPlaying')}</span>{/if}
      </button>
      <!-- its own button, next to the picture (not inside it): the keyboard reaches it too -->
      {#if extras.media}<button class="playpause" aria-label={extras.media.playing ? t('i.common.pause') : t('i.common.play')}
        onclick={() => act({ do: 'media', action: 'toggle' })}><Swap name={extras.media.playing ? 'pause' : 'play'} size={13} /></button>{/if}
    </div>

    <button class="pic agents" onclick={() => go('agents')}>
      {#if limits?.fiveHour || limits?.sevenDay}
        <!-- the plan's usage: these five hours outside, the week inside -->
        <svg class="rings" viewBox="0 0 60 60" aria-hidden="true">
          <circle cx="30" cy="30" r="24" /><circle class="v" cx="30" cy="30" r="24" pathLength="100" stroke-dasharray={ring(limits.fiveHour?.used)} />
          <circle cx="30" cy="30" r="16" /><circle class="v two" cx="30" cy="30" r="16" pathLength="100" stroke-dasharray={ring(limits.sevenDay?.used)} />
        </svg>
      {:else}<i class="glyph"><Icon name="agents" size={26} /></i>{/if}
      {#if busy.length}<b>{busy.length > 1 ? t('i.home.working', { n: busy.length }) : busy[0]!.project}</b><span>{detailText(busy[0]!.detail)}</span>
      {:else if sessions.length}<b>{sessions[0]!.project}</b><span>{t('i.home.allDone')}</span>
      {:else}<b>{t('i.page.agents')}</b><span>{t('i.home.quiet')}</span>{/if}
    </button>

    <button class="pic timer" onclick={() => go('focus')}>
      {#if extras.focus}
        <svg class="rings" viewBox="0 0 60 60" aria-hidden="true"><circle class="ticks" cx="30" cy="30" r="22" pathLength="60" /><circle class="ticks v" cx="30" cy="30" r="22" pathLength="60" mask="url(#home-left)" />
          <mask id="home-left" maskUnits="userSpaceOnUse" x="0" y="0" width="60" height="60"><circle cx="30" cy="30" r="22" pathLength="100" stroke="#fff" stroke-width="12" stroke-dasharray={ring((focusLeft(extras.focus, now) / extras.focus.seconds) * 100)} /></mask></svg>
        <b class="num">{clock(focusLeft(extras.focus, now) * 1000)}</b><span>{extras.focus.left !== undefined ? t('i.home.paused') : t('i.page.focus')}</span>
      {:else}<i class="glyph"><Icon name="focus" size={26} /></i><b>{t('i.page.focus')}</b><span>{t('i.home.startTimer')}</span>{/if}
    </button>
  </div>

  {#if line.marks.length}
    <button class="day" onclick={() => go('notes')} aria-label={line.marks.map(m => `${hhmm(m.at)} ${nameOf(m)}`).join(', ')}>
      {#if line.next}<span class="say"><b>{nameOf(line.next)}</b> {until(line.next.at)}</span>{/if}
      <span class="track">
        <i class="past" style:width={place(now)}></i>
        {#each line.marks as m, i (i)}<i class="mark {m.kind}" class:done={m.done || (!m.end && m.at < now)} class:next={m === line.next} title="{hhmm(m.at)} {nameOf(m)}"
          style:inset-inline-start={place(Math.max(m.at, line.from))} style:width={m.end ? `calc(${place(Math.min(m.end, line.to))} - ${place(Math.max(m.at, line.from))})` : undefined}></i>{/each}
        <i class="now" style:inset-inline-start={place(now)}></i>
      </span>
      <span class="hours">{#each hours as h (h)}<span style:inset-inline-start={place(h)}>{hourOf(h)}</span>{/each}</span>
    </button>
  {/if}

  <!-- the other connectors, and the shelf -->
  <div class="chips">
    {#each others as w (w.plugin + '/' + w.id)}
      <button class="chip tone-{w.tone ?? 'info'}" disabled={!w.link} title={[w.title, w.text, ...(w.lines ?? [])].filter(Boolean).join('\n')} onclick={() => act({ do: 'widget.open', plugin: w.plugin, id: w.id })}>
        {#if w.icon && !/^[a-z-]+$/.test(w.icon)}<span>{w.icon}</span>{:else}<Icon name={w.icon ?? 'grid'} size={13} />{/if}<span class="ctext">{w.text}</span></button>
    {/each}
    <button class="chip" title={t('i.home.dropHint')} onclick={() => go('files')}><Icon name="files" size={13} />{extras.shelf.length ? t('i.home.onShelf', { n: extras.shelf.length }) : t('i.page.files')}</button>
    {#if todos.total}<button class="chip" onclick={() => go('notes')}><Icon name="check" size={13} />{t('i.todo.today', { done: todos.done, total: todos.total })}</button>{/if}
    <!-- wireless accessories' batteries, lowest first -->
    {#each extras.accessories as a (a.name)}
      <span class="chip acc" class:low={a.level <= BATTERY_LOW && !a.charging} title="{t('i.home.batteries')}: {a.name}"><Icon name={ICON[a.kind]} size={13} /><span class="ctext">{a.name}</span><i class="level" class:charging={a.charging} style:--l="{a.level}%"></i>{a.charging ? '⚡\uFE0E ' : ''}{a.level}%</span>
    {/each}
  </div>

  <!-- the day in numbers, each part only when there is one -->
  <div class="facts muted">
    {#if shownDay}
      {@const d = shownDay.d}
      <button class="ghost fact" onclick={() => go('agents')}>{shownDay.label}: {t('i.day.done', { n: d.tasks })}{#if d.seconds}{' · '}{t('i.day.time', { time: span(d.seconds) })}{/if}{#if d.files}{' · '}{t('i.day.files', { n: d.files })}{/if}{#each Object.entries(d.spent) as [a, s]}{#if spentOf(s!) > 0}{' · '}{spentLine(a, s!)}{/if}{/each}</button>
    {/if}
    {#if extras.prayer && !line.marks.some(m => m.kind === 'prayer')}<span><Icon name="moon" size={12} />{t('i.prayer.next', { name: t(`prayer.${extras.prayer.name}`), time: hhmm(extras.prayer.at) })}</span>{/if}
    {#if extras.screen.length}<span title={extras.screen.map(a => `${a.name} ${span(a.seconds)}`).join(' · ')}><Icon name="history" size={12} />{t('i.screen.today', { apps: `${extras.screen[0]!.name} ${span(extras.screen[0]!.seconds)}` })}</span>{/if}
    {#if extras.glasses}<span><Icon name="water" size={12} />{t('i.well.today', { n: extras.glasses })}</span>{/if}
  </div>

  <!-- quick controls: what you change often, one click away -->
  <div class="quick">
    {#if r}
      <button class="qbtn" class:on={r.wifi} title={t('i.home.wifi')} aria-label="Wi-Fi" aria-pressed={!!r.wifi}
        onclick={() => act({ do: 'radio', kind: 'wifi', on: !r.wifi })} oncontextmenu={e => { e.preventDefault(); act({ do: 'open', what: 'wifi' }) }}><Icon name="wifi" size={15} /></button>
      <button class="qbtn" class:on={r.bluetooth} title={t('i.home.bluetooth')} aria-label="Bluetooth" aria-pressed={!!r.bluetooth}
        onclick={() => act({ do: 'radio', kind: 'bluetooth', on: !r.bluetooth })} oncontextmenu={e => { e.preventDefault(); act({ do: 'open', what: 'bluetooth' }) }}><Icon name="bluetooth" size={15} /></button>
    {/if}
    {#if extras.volume}
      <label class="vol" title={t('i.music.volume')}>
        <button class="qbtn" aria-label={t(extras.volume.muted ? 'i.quick.unmute' : 'i.quick.mute')} aria-pressed={extras.volume.muted} onclick={() => act({ do: 'volume', muted: !extras.volume!.muted })}><Swap name={extras.volume.muted ? 'mute' : 'volume'} size={14} /></button>
        <input type="range" min="0" max="100" value={extras.volume.level} onchange={e => act({ do: 'volume', volume: Number((e.currentTarget as HTMLInputElement).value) })} aria-label={t('i.music.volume')} />
      </label>
    {/if}
    {#if extras.mic !== null}
      <button class="qbtn" class:off={extras.mic} aria-pressed={extras.mic} title={t(extras.mic ? 'i.quick.micOn' : 'i.quick.micOff')} aria-label={t(extras.mic ? 'i.quick.micOn' : 'i.quick.micOff')} onclick={() => act({ do: 'mic.toggle' })}><Swap name={extras.mic ? 'micoff' : 'mic'} size={14} /></button>
    {/if}
    {#if extras.power}
      <div class="seg" use:pill role="group" aria-label={t('i.quick.power')}>
        {#each ['efficiency', 'balanced', 'performance'] as const as p}<button class:on={extras.power === p} aria-pressed={extras.power === p} onclick={() => act({ do: 'power', mode: p })}>{t(`i.quick.${p}`)}</button>{/each}
      </div>
    {/if}
    <span class="load muted">{t('i.home.cpuChip')} <Num text={`${extras.system.cpu}`} />% · {t('i.home.ramChip')} <Num text={`${extras.system.ram}`} />%</span>
    <button class="qbtn" title={t('i.home.settings')} aria-label={t('i.home.settings')} onclick={() => act({ do: 'settings.open' })}><Icon name="settings" size={15} /></button>
  </div>
</div>

<style>
  .home { gap: 9px; padding: 10px 18px 10px; max-height: 376px; overflow-y: auto; scrollbar-width: none; } /* everything at once is taller than the island: then it scrolls */
  .home > * { flex: none; }
  .top { display: flex; flex-wrap: wrap; gap: 8px; }
  .when { flex: 1 1 150px; min-width: 0; display: flex; flex-direction: column; align-items: flex-start; }
  .big { font-family: 'Segoe UI Variable Display', var(--font); font-size: 4.3em; line-height: 1; font-weight: 600; letter-spacing: -0.045em; margin: 4px 0 8px -2px; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .big small { font-size: 0.26em; letter-spacing: 0; margin-inline-start: 6px; color: var(--muted); }
  .update { display: inline-flex; align-items: center; gap: 6px; margin-top: 8px; padding: 4px 12px; font-size: 0.86em; }

  /* the pictures */
  .pic { position: relative; width: 108px; height: 102px; padding: 0 11px 9px; border-radius: var(--r-xl); overflow: hidden; display: flex; flex-direction: column; justify-content: flex-end; align-items: stretch; text-align: start; background: var(--sheet) var(--surface1); box-shadow: var(--lift); transition: translate var(--fast) var(--ease), scale var(--quick) var(--ease); }
  .pic::before { content: ''; position: absolute; z-index: 2; inset: 0; border-radius: inherit; pointer-events: none; box-shadow: var(--edge); }
  .weather::before, .music.art::before { box-shadow: inset 0 0 0 0.5px #ffffff2e, inset 0 1px 0 #ffffff33; }
  .pic:disabled { opacity: 1; }
  .pic:not(:disabled):hover { translate: 0 -2px; }
  .pic b, .pic > span { position: relative; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; line-height: 1.3; }
  .pic b { font-weight: 600; }
  .pic > span { font-size: 0.86em; color: color-mix(in srgb, var(--text) 74%, transparent); }
  .glyph { position: absolute; top: 14px; inset-inline-start: 11px; color: var(--muted); }
  .weather, .weather:not(:disabled):hover { background: linear-gradient(#5d7da8, #2c4260); color: #fff; }
  .weather > span, .music.art > span { color: #ffffffd9; }
  .weather .temp { font-size: 1.7em; line-height: 1.05; }
  .music.art, .music.art:hover { color: #fff; background: #17131c; }
  .music img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .music.art::after { content: ''; position: absolute; inset: 30% 0 0; background: linear-gradient(transparent, #0f0a14eb 72%); }
  .music.art b, .music.art > span { z-index: 1; }
  .picwrap { position: relative; }
  .playpause { position: absolute; z-index: 3; box-shadow: 0 2px 8px #0006; inset-inline-end: 8px; top: 8px; width: 30px; height: 30px; padding: 0; border-radius: 50%; display: grid; place-items: center; background: var(--text); color: var(--background); }
  .playpause:hover:not(:disabled) { background: color-mix(in srgb, var(--text), var(--background) 14%); }
  .agents, .agents:not(:disabled):hover { background: linear-gradient(160deg, color-mix(in srgb, var(--running) 32%, transparent), color-mix(in srgb, var(--running) 10%, transparent)); }
  .timer, .timer:not(:disabled):hover { background: linear-gradient(160deg, color-mix(in srgb, var(--accent) 36%, transparent), color-mix(in srgb, var(--accent) 12%, transparent)); }
  .rings { position: absolute; top: 7px; inset-inline-start: 9px; width: 56px; height: 56px; transform: rotate(-90deg); fill: none; }
  .rings circle { fill: none; stroke: var(--surface3); stroke-width: 5.5; stroke-linecap: round; }
  .agents .v { stroke: var(--running); transition: stroke-dasharray var(--slow) var(--ease); }
  .agents .two { stroke: color-mix(in srgb, var(--running) 55%, var(--text)); }
  .rings .ticks { stroke-width: 7; stroke-linecap: butt; stroke-dasharray: 0.7 1.8; }
  .rings .ticks.v { stroke: var(--accent-text); }
  .rings mask circle { stroke: #fff; stroke-width: 12; stroke-linecap: butt; }

  /* the day */
  .day, .day:hover:not(:disabled) { display: block; width: 100%; padding: 0; border-radius: var(--r-s); background: none; text-align: start; }
  .day:active:not(:disabled) { scale: none; }
  .say { display: block; margin-bottom: 9px; color: var(--muted); }
  .say b { font-weight: 600; color: var(--text); }
  .track { position: relative; display: block; height: 10px; border-radius: 5px; background: var(--surface1); box-shadow: var(--well); }
  .track i { position: absolute; top: 0; height: 10px; border-radius: 5px; }
  .past { inset-inline-start: 0; background: linear-gradient(90deg, var(--surface1), color-mix(in srgb, var(--text) 20%, transparent)); }
  .past:dir(rtl) { background: linear-gradient(-90deg, var(--surface1), color-mix(in srgb, var(--text) 20%, transparent)); }
  .mark { min-width: 10px; width: 10px; background: color-mix(in srgb, var(--accent) 65%, var(--text)); }
  .mark:not(.focus) { margin-inline-start: -5px; }
  .mark.task { background: var(--question); }
  .mark.prayer { background: var(--done); }
  .mark.focus { background: color-mix(in srgb, var(--accent) 60%, transparent); }
  .mark.done { background: color-mix(in srgb, var(--text) 38%, transparent); }
  .mark.next { min-width: 22px; box-shadow: 0 0 12px color-mix(in srgb, var(--accent) 70%, transparent); }
  .track .now { top: -5px; width: 3px; height: 20px; margin-inline-start: -1.5px; background: var(--text); box-shadow: 0 0 0 2.5px var(--background); }
  .hours { position: relative; display: block; height: 14px; margin-top: 6px; font-size: 0.8em; color: var(--muted); font-variant-numeric: tabular-nums; }
  .hours span { position: absolute; transform: translateX(-50%); }
  .hours:dir(rtl) span { transform: translateX(50%); }
  .hours span:first-child { transform: none; }
  .hours span:last-child:not(:first-child) { transform: translateX(-100%); }
  .hours:dir(rtl) span:last-child:not(:first-child) { transform: translateX(100%); }

  .chips { display: flex; flex-wrap: wrap; gap: 6px; font-size: 0.88em; }
  .chip { display: inline-flex; align-items: center; gap: 6px; height: 28px; padding: 0 11px; border-radius: var(--r-pill); background: var(--sheet); box-shadow: var(--edge); white-space: nowrap; font-variant-numeric: tabular-nums; }
  .chip:not(:disabled):hover { background: var(--sheet) var(--surface1); }
  .chip:disabled { opacity: 1; }
  .chip :global(svg) { color: var(--muted); }
  .ctext { max-width: 124px; overflow: hidden; text-overflow: ellipsis; }
  /* a small gauge says it before the number does */
  .level { --b: color-mix(in srgb, var(--text) 72%, transparent); width: 18px; height: 9px; border-radius: 3px; background: linear-gradient(90deg, var(--b) var(--l), var(--surface3) 0); }
  .level:dir(rtl) { background: linear-gradient(-90deg, var(--b) var(--l), var(--surface3) 0); }
  .level.charging { --b: var(--done); }
  .num { font-variant-numeric: tabular-nums; }
  .low .level { --b: var(--question); }
  .chip.tone-ok :global(svg) { color: var(--done); }
  .chip.tone-warn :global(svg), .chip.low { color: var(--question); }
  .chip.tone-error :global(svg) { color: var(--error); }

  .facts { display: flex; flex-wrap: wrap; gap: 2px 14px; font-size: 0.86em; }
  .facts > span { display: inline-flex; align-items: center; gap: 5px; }
  .facts .fact { padding: 0; }
  .facts .fact:hover { background: none; }

  .quick { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; font-size: 0.86em; }
  .vol { display: inline-flex; align-items: center; gap: 6px; }
  .vol input { width: 100px; }
  .qbtn { width: 32px; height: 32px; padding: 0; display: inline-grid; place-items: center; background: var(--surface2); box-shadow: var(--edge); color: var(--muted); }
  .qbtn:hover:not(:disabled) { background: var(--surface3); color: var(--text); }
  .qbtn.on, .qbtn.on:hover:not(:disabled) { background: var(--text); color: var(--background); box-shadow: var(--lift); }
  .qbtn.off, .qbtn.off:hover:not(:disabled) { color: var(--error); }
  .load { margin-inline-start: auto; font-variant-numeric: tabular-nums; }
</style>
