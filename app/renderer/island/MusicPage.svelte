<script lang="ts">
  // Music: what plays on this PC (any player, from Windows' media controls). Cover with the player it comes from, song, a
  // progress line you can click to jump (a wave while it plays), controls, volume, and the lyrics beside it, large: a
  // column that follows the song. The cover, blurred, colours the page.
  import Empty from './Empty.svelte'
  import { lyricIndex, positionNow, type Action, type ExtrasState } from '../../shared/extras'
  import Icon from './Icon.svelte'
  import Wave from './Wave.svelte'
  import Words from './Words.svelte'
  import { clock, hhmm } from './pages'
  import { t } from '../i18n.svelte'

  // the player the music comes from, in words ("SpotifyAB.SpotifyMusic_…!Spotify" → "Spotify")
  const SOURCES: [RegExp, string][] = [[/spotify/i, 'Spotify'], [/msedge|edge/i, 'Edge'], [/chrome/i, 'Chrome'], [/firefox/i, 'Firefox'], [/brave/i, 'Brave'],
    [/opera/i, 'Opera'], [/applemusic|apple/i, 'Apple Music'], [/zune|mediaplayer|music\.ui/i, 'Media Player'], [/vlc/i, 'VLC'], [/youtube/i, 'YouTube'], [/deezer/i, 'Deezer'], [/tidal/i, 'TIDAL']]
  const sourceOf = (app: string) => SOURCES.find(([r]) => r.test(app))?.[1] ?? app.replace(/^.*!/, '').replace(/\.exe$/i, '').slice(0, 16)
  let lyricList = $state<HTMLDivElement>()
  // Player (both side by side) or Lyrics (the words alone, wide and big)
  let view = $state<'player' | 'lyrics'>('player')
  // each app's own volume (Windows' volume mixer): read while it is open
  let mixer = $state(false)
  $effect(() => {
    if (!mixer) return
    act({ do: 'mixer.refresh' })
    const timer = setInterval(() => act({ do: 'mixer.refresh' }), 3000)
    return () => clearInterval(timer)
  })
  // the line sung now, in the middle of the column (the list scrolls itself)
  $effect(() => {
    const el = lyricList?.children[line] as HTMLElement | undefined
    if (lyricList && el) lyricList.scrollTo({ top: el.offsetTop - lyricList.clientHeight / 2 + el.offsetHeight / 2, behavior: reduced ? 'auto' : 'smooth' })
  })
  let { extras, now, color, act, reduced }: { extras: ExtrasState; now: number; color: string | null; act: (a: Action) => void; reduced: boolean } = $props()
  const m = $derived(extras.media)
  const pos = $derived(m ? positionNow(m, now) : 0)
  const line = $derived(extras.lyrics && m ? lyricIndex(extras.lyrics, pos + 250) : -1) // a quarter second early reads better
  // the system volume; while you drag, your value wins (Windows' answer catches up on its own)
  let volume = $state(50)
  let dragging = false
  $effect(() => { if (!dragging && extras.volume) volume = extras.volume.level })

  // the keyboard: arrows 5 s, Page Up/Down 30 s, Home/End the start and the end
  function seekKey(e: KeyboardEvent) {
    if (!m?.canSeek || !m.durationMs) return
    const step = { ArrowRight: 5000, ArrowUp: 5000, ArrowLeft: -5000, ArrowDown: -5000, PageUp: 30000, PageDown: -30000 }[e.key]
    const to = e.key === 'Home' ? 0 : e.key === 'End' ? m.durationMs - 1000 : step !== undefined ? pos + step : null
    if (to === null) return
    e.preventDefault()
    act({ do: 'media', action: 'seek', positionMs: Math.max(0, Math.min(m.durationMs, Math.round(to))) })
  }
  // the cover leans toward the mouse
  let lean = $state('')
  function tilt(e: PointerEvent) {
    if (reduced) return
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect()
    lean = `perspective(600px) rotateY(${((e.clientX - r.left) / r.width - 0.5) * 16}deg) rotateX(${(0.5 - (e.clientY - r.top) / r.height) * 16}deg)`
  }
  function seek(e: MouseEvent) {
    if (!m?.canSeek || !m.durationMs) return
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect()
    act({ do: 'media', action: 'seek', positionMs: Math.round(((e.clientX - r.left) / r.width) * m.durationMs) })
  }
</script>

<div class="page music" style:--album={color ?? '255, 255, 255'} style:--line={color ? `rgb(${color})` : 'var(--text)'}>
  {#if m && extras.art}<div class="wash" aria-hidden="true"><img src={extras.art} alt="" /></div>{/if}
  <div class="page-head"><span class="page-title">{t('i.page.music')}</span>
    <button class="ghost" class:on={mixer} aria-pressed={mixer} onclick={() => (mixer = !mixer)}><Icon name="volume" size={13} />{t('i.mixer.apps')}</button>
    {#if m && extras.lyrics}
      <div class="seg" role="group" aria-label={t('i.music.view')}>
        <button class:on={view === 'player'} aria-pressed={view === 'player'} onclick={() => (view = 'player')}>{t('i.music.player')}</button>
        <button class:on={view === 'lyrics'} aria-pressed={view === 'lyrics'} onclick={() => (view = 'lyrics')}>{t('i.music.lyrics')}</button>
      </div>
    {/if}{#if m?.playing}<Wave color="var(--line)" bars={7} height={18} />{/if}<span class="page-time">{hhmm(now)}</span><span class="pip-room"></span></div>
  {#if mixer}
    <div class="mixer">
      {#each extras.mixer ?? [] as app (app.name)}
        <div class="app">
          <button class="icon ghost" aria-label={t(app.muted ? 'i.quick.unmute' : 'i.quick.mute')} aria-pressed={app.muted} onclick={() => act({ do: 'mixer.set', name: app.name, muted: !app.muted })}><Icon name={app.muted ? 'mute' : 'volume'} size={14} /></button>
          <span class="aname">{app.name}</span>
          <input type="range" min="0" max="100" value={app.volume} aria-label={app.name} onchange={e => act({ do: 'mixer.set', name: app.name, volume: Number((e.currentTarget as HTMLInputElement).value) })} />
          <span class="aval">{app.volume}%</span>
        </div>
      {:else}
        <div class="empty">{t('i.mixer.none')}</div>
      {/each}
    </div>
  {:else if !m}
    <Empty icon="music" text={t('i.music.nothing')} />
  {:else}
    <div class="body" class:withLyrics={!!extras.lyrics} class:lyricsOnly={!!extras.lyrics && view === 'lyrics'}>
    <div class="player">
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="coverbox" onpointermove={tilt} onpointerleave={() => (lean = '')}>
      <div class="lean" style:transform={lean || undefined}>
        {#if extras.art}<img class="cover" src={extras.art} alt="" />{:else}<div class="cover none"><Icon name="music" size={34} /></div>{/if}
        {#if m.app}<span class="source">{sourceOf(m.app)}</span>{/if}
      </div>
    </div>
    <div class="info">
      <div class="title" title={m.title}>{m.title}</div>
      <div class="by">{m.artist}{m.album ? ` · ${m.album}` : ''}</div>
      <span class="space"></span>
    <div class="progress" role="slider" tabindex="0" aria-label={t('i.music.position')} aria-valuemin={0} aria-valuemax={Math.round((m.durationMs ?? 0) / 1000)} aria-valuenow={Math.round(pos / 1000)} aria-valuetext={clock(pos)} onclick={seek} onkeydown={seekKey} class:seekable={m.canSeek} class:wavy={m.playing && !reduced}>
      <!-- the played part waves while it plays (flat when paused) -->
      <div class="fill" class:wavy={m.playing && !reduced} style:width="{m.durationMs ? (pos / m.durationMs) * 100 : 0}%"></div>
    </div>
    <div class="times muted"><span>{clock(pos)}</span><span>{m.durationMs ? clock(m.durationMs) : ''}</span></div>
      <div class="controls">
        <button class="icon ghost" aria-label={t('i.music.previous')} disabled={!m.canPrevious} onclick={() => act({ do: 'media', action: 'previous' })}><Icon name="previous" size={17} /></button>
        <button class="icon play" aria-label={m.playing ? t('i.common.pause') : t('i.common.play')} onclick={() => act({ do: 'media', action: 'toggle' })}><Icon name={m.playing ? 'pause' : 'play'} size={18} /></button>
        <button class="icon ghost" aria-label={t('i.music.next')} disabled={!m.canNext} onclick={() => act({ do: 'media', action: 'next' })}><Icon name="next" size={17} /></button>
        <label class="vol" title={t('i.music.volume')}><Icon name="volume" size={14} /><input type="range" min="0" max="100" bind:value={volume} oninput={() => { dragging = true; act({ do: 'volume', volume }) }} onchange={() => (dragging = false)} aria-label={t('i.music.volume')} /></label>
      </div>
    </div>
    </div>
    {#if extras.lyrics}
      <!-- every line in a column that follows the song: the one sung now is bright, the others fade; a click jumps there -->
      <div class="lyrics" bind:this={lyricList}>
        {#each extras.lyrics as l, i (i)}
          <button class="ly" class:now={i === line} class:past={i < line} disabled={!m.canSeek} onclick={() => act({ do: 'media', action: 'seek', positionMs: l.t })}>{#if i === line && l.text && !reduced}<Words text={l.text} elapsed={positionNow(m, Date.now()) + 250 - l.t} length={(extras.lyrics[i + 1]?.t ?? l.t + 5000) - l.t} playing={m.playing} />{:else}{l.text || '♪'}{/if}</button>
        {/each}
      </div>
    {/if}
    </div>
  {/if}
</div>

<style>
  .music { padding-bottom: 14px; }
  /* the cover's own colours, over the whole island (behind the page row too) */
  .wash { position: absolute; z-index: -1; inset: -60px 0 0; overflow: hidden; opacity: 0.42; pointer-events: none; -webkit-mask: linear-gradient(100deg, #000, transparent 80%); mask: linear-gradient(100deg, #000, transparent 80%); }
  .wash:dir(rtl) { -webkit-mask: linear-gradient(-100deg, #000, transparent 80%); mask: linear-gradient(-100deg, #000, transparent 80%); }
  .wash img { position: absolute; inset: -20%; width: 140%; height: 140%; object-fit: cover; filter: blur(44px); }
  .mixer { display: flex; flex-direction: column; gap: 4px; max-height: 200px; overflow: auto; padding-bottom: 8px; }
  .app { display: flex; align-items: center; gap: 10px; }
  .aname { width: 140px; flex: none; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .app input { flex: 1; }
  .aval { width: 40px; text-align: end; font-variant-numeric: tabular-nums; color: var(--muted); font-size: 0.85em; }
  .page-head .ghost.on { color: var(--text); background: var(--surface2); }
  .body { display: flex; flex-direction: column; gap: 10px; }
  .body.withLyrics { display: grid; grid-template-columns: minmax(0, 1.5fr) minmax(0, 1fr); gap: 20px; align-items: start; }
  .body.lyricsOnly { grid-template-columns: 1fr; }
  .body.lyricsOnly .player { display: none; }
  .body.lyricsOnly .lyrics { height: 190px; padding: 70px 0; }
  .body.lyricsOnly .ly { text-align: center; font-size: 1.12em; }
  .body.lyricsOnly .ly.now { font-size: 1.4em; }
  .seg { display: flex; gap: 2px; padding: 2px; border-radius: var(--r-pill); background: var(--surface1); }
  .seg button { padding: 3px 12px; font-size: 0.84em; background: none; color: var(--muted); }
  .seg button.on { background: var(--surface3); color: var(--text); }
  .player { display: flex; gap: 18px; min-width: 0; }
  .coverbox { flex: none; }
  .lean { position: relative; transition: transform 0.25s ease-out; }
  .source { position: absolute; inset-inline-end: 8px; bottom: 8px; padding: 1px 7px; border-radius: var(--r-pill); font-size: 10px; font-weight: 600;
    background: rgb(var(--album)); color: #111; box-shadow: 0 2px 8px #0006; }
  .cover { display: block; width: 148px; height: 148px; border-radius: 20px; object-fit: cover; box-shadow: 0 12px 28px #0007; }
  .cover.none { display: grid; place-items: center; background: var(--surface2); color: var(--muted); }
  .info { min-width: 0; flex: 1; display: flex; flex-direction: column; }
  .title { font: 600 1.45em/1.15 'Segoe UI Variable Display', var(--font); letter-spacing: -0.01em; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; padding-bottom: 2px; }
  .by { color: color-mix(in srgb, var(--text) 72%, transparent); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .space { flex: 1; min-height: 14px; }
  .controls { display: flex; align-items: center; gap: 4px; margin: 4px 0 0 -6px; }
  .controls .ghost { color: var(--text); }
  button.play { width: 42px; height: 42px; }
  .play, .play:hover:not(:disabled) { background: var(--text); color: var(--background); }
  .vol { margin-inline-start: auto; display: inline-flex; align-items: center; gap: 6px; color: var(--muted); }
  .vol input { width: 66px; }
  /* a 5 px line in a 21 px target (Fitts; WCAG 2.5.8) */
  .progress { position: relative; height: 21px; padding: 8px 0; margin: -8px 0; /* border-box: the line is the 5 px inside */
    --wave: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='18' height='10'%3E%3Cpath d='M0 5 Q4.5 0 9 5 T18 5' fill='none' stroke='black' stroke-width='2.4'/%3E%3C/svg%3E") repeat-x 0 0 / 18px 10px; }
  /* the whole song's length: the played line's own shape and colour, faded */
  .progress::before { content: ''; position: absolute; inset: 8px 0; border-radius: 3px; background: color-mix(in srgb, var(--line) 30%, transparent); }
  .progress.seekable { cursor: pointer; }
  .fill { position: relative; height: 100%; border-radius: 3px; background: var(--line); } /* no transition: it moves about 1 px a second, and an endless one repaints at the screen's full rate */
  /* a wave cut out of the line and its track, in step (a still shape: no frames to draw); flat again when paused */
  .fill.wavy { height: 10px; margin-top: -2.5px; border-radius: 0; -webkit-mask: var(--wave); mask: var(--wave); }
  .progress.wavy::before { inset: 5.5px 0; border-radius: 0; -webkit-mask: var(--wave); mask: var(--wave); }
  .times { display: flex; justify-content: space-between; font-size: 0.82em; margin-top: 3px; font-variant-numeric: tabular-nums; }
  .lyrics { position: relative; display: flex; flex-direction: column; gap: 6px; height: 150px; overflow-y: auto; scrollbar-width: none; padding: 50px 0;
    -webkit-mask: linear-gradient(transparent, #000 30%, #000 70%, transparent); mask: linear-gradient(transparent, #000 30%, #000 70%, transparent); }
  .lyrics::-webkit-scrollbar { display: none; }
  .ly { background: none; padding: 2px 6px; border-radius: var(--r-s); font: 600 1.3em/1.22 'Segoe UI Variable Display', var(--font); text-align: start; color: var(--text); opacity: 0.38; transition: color 0.3s, opacity 0.3s; }
  .ly.past { opacity: 0.24; }
  .ly.now, .ly.now:disabled { opacity: 1; }
  .ly:not(:disabled):hover { color: var(--text); background: var(--surface1); }
  .ly:disabled { cursor: default; opacity: 0.38; }
  .ly.past:disabled { opacity: 0.24; }
</style>
