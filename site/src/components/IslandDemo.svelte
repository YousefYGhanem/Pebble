<script module lang="ts">
  export type IslandState = 'resting' | 'music' | 'working' | 'ask' | 'done' | 'stopped'
</script>

<script lang="ts">
  import { site } from '../lib/i18n.svelte'
  import type { PipMood } from '../../content/types'
  import PipCanvas from './PipCanvas.svelte'

  // A live HTML/CSS recreation of the island: one shell that springs between sizes, one layer per state.
  let { state, interactive = false, hello = false, loved = false, onanswer }: {
    state: IslandState
    interactive?: boolean
    hello?: boolean
    /** you just answered from the island: Pip shows love on "done" */
    loved?: boolean
    onanswer?: (allow: boolean) => void
  } = $props()

  const d = $derived(site.c.demo)
  const s = $derived(site.c.statuses)
  const MOOD: Record<IslandState, PipMood> = { resting: 'idle', music: 'dancing', working: 'focused', ask: 'alert', done: 'happy', stopped: 'sad' }
  const mood = $derived(state === 'done' && loved ? 'love' : MOOD[state])
</script>

<div class="island" data-state={state} role="group" aria-label={d.label}>
  <div class="shell">
    <div class="layer resting" inert={state !== 'resting'}>
      <span class="time">{d.time}</span>
    </div>
    <div class="layer line" inert={state !== 'music'} data-for="music">
      <span class="art" aria-hidden="true"></span>
      <span class="text"><b>{d.music.song}</b> · {d.music.artist}</span>
      <span class="eq" aria-hidden="true"><i></i><i></i><i></i><i></i></span>
    </div>
    <div class="layer line" inert={state !== 'working'} data-for="working">
      <span class="glyph working" aria-hidden="true"></span>
      <span class="sr">{s.working}:</span>
      <span class="text"><b>{d.project}</b> · {d.working}</span>
    </div>
    <div class="layer ask" inert={state !== 'ask'}>
      <small>{d.agent} · {s.needs}</small>
      <strong>{d.asks}</strong>
      <span class="q">{d.question}</span>
      <span class="buttons">
        <button type="button" class="deny" tabindex={interactive && state === 'ask' ? 0 : -1} onclick={() => onanswer?.(false)}>{d.deny}</button>
        <button type="button" class="allow" tabindex={interactive && state === 'ask' ? 0 : -1} onclick={() => onanswer?.(true)}>{d.allow}</button>
      </span>
    </div>
    <div class="layer line" inert={state !== 'done'} data-for="done">
      <span class="glyph done" aria-hidden="true">✓</span>
      <span class="text"><b>{d.project}</b> · {d.done}</span>
    </div>
    <div class="layer line" inert={state !== 'stopped'} data-for="stopped">
      <span class="glyph stopped" aria-hidden="true">!</span>
      <span class="text"><b>{d.project}</b> · {d.denied}</span>
    </div>
    <span class="pip"><PipCanvas {mood} {hello} scale={0.6} /></span>
  </div>
  {#if interactive}<span class="sr" aria-live="polite">{state === 'ask' ? `${d.asks}: ${d.question}` : state === 'done' ? d.done : state === 'stopped' ? d.denied : ''}</span>{/if}
</div>

<style>
  /* registered, so the light's colour fades and the lap can turn (names are global in CSS: Acts.svelte has --lap too) */
  @property --glow { syntax: '<color>'; inherits: true; initial-value: #7c5cff; }
  @property --lit { syntax: '<number>'; inherits: true; initial-value: 0.42; }
  @property --lap { syntax: '<angle>'; inherits: false; initial-value: 0deg; }

  .island {
    --w: 12em; --h: 2.75em; --r: 1.375em;
    position: relative;
    display: flex;
    justify-content: center;
    block-size: 8.8em;
    font-size: var(--island-size, 14px);
    pointer-events: none;
  }
  .island[data-state='working'], .island[data-state='music'] { --w: 21em; }
  .island[data-state='done'], .island[data-state='stopped'] { --w: 19.5em; }
  .island[data-state='ask'] { --w: 27em; --h: 8.4em; --r: 1.6em; }

  .shell {
    position: relative;
    inline-size: min(var(--w), 100%);
    block-size: var(--h);
    border-radius: var(--r);
    /* lit from inside, from Pip's place: the colour is the state */
    background:
      radial-gradient(14em 7em at calc(100% - 1.8em) 40%, rgb(from var(--glow) r g b / var(--lit)), transparent 75%),
      radial-gradient(60% 2.4em at 70% 100%, rgb(from var(--glow) r g b / calc(var(--lit) * 0.8)), transparent),
      linear-gradient(180deg, #1b1a24, #0c0b11 60%);
    box-shadow:
      inset 0 1px 0 rgb(255 255 255 / 0.09),
      inset 0 0 0 1px rgb(255 255 255 / 0.06),
      0 18px 50px -12px rgb(0 0 0 / 0.8),
      0 0 0 1px rgb(0 0 0 / 0.6),
      0 0 60px -10px rgb(from var(--glow) r g b / 0.4);
    transition:
      inline-size 0.6s var(--spring),
      block-size 0.6s var(--spring),
      border-radius 0.6s var(--spring),
      --glow 0.6s ease,
      --lit 0.6s ease;
    overflow: hidden;
    pointer-events: auto;
    contain: layout paint;
    color: #f3f3f6;
  }
  .island[data-state='resting'] .shell { --glow: #7c5cff; --lit: 0.16; }
  .island[data-state='working'] .shell { --glow: #3b82f6; }
  .island[data-state='music'] .shell { --glow: #ec4899; }
  .island[data-state='ask'] .shell { --glow: #f59e0b; }
  .island[data-state='done'] .shell { --glow: #22c55e; }
  .island[data-state='stopped'] .shell { --glow: #ef4444; }

  /* someone works: a light runs round the edge (a thin ring cut out of a turning gradient) */
  .shell::after {
    content: ''; position: absolute; inset: 0; border-radius: inherit; padding: 1.5px; pointer-events: none;
    background: conic-gradient(from var(--lap), transparent 62%, #3b82f6 88%, #a5c8ff 99%, transparent);
    mask: linear-gradient(#000 0 0) content-box exclude, linear-gradient(#000 0 0);
    opacity: 0; transition: opacity 0.4s;
  }
  .island[data-state='working'] .shell::after { opacity: 1; animation: lap 2.6s linear infinite; }
  @keyframes lap { to { --lap: 360deg; } }
  @media (prefers-reduced-motion: reduce) { .island[data-state='working'] .shell::after { animation: none; } }

  .layer {
    position: absolute;
    /* physical sides: Pip keeps his spot on the right in both directions, like in the app */
    inset: 0 3.2em 0 0;
    display: flex;
    align-items: center;
    gap: 0.6em;
    padding: 0 0.4em 0 1.1em;
    opacity: 0;
    translate: 0 -0.4em;
    transition: opacity 0.2s ease, translate 0.35s var(--ease-out);
    white-space: nowrap;
    font-size: 0.93em;
  }
  .island[data-state='resting'] .resting,
  .island[data-state='music'] [data-for='music'],
  .island[data-state='working'] [data-for='working'],
  .island[data-state='ask'] .ask,
  .island[data-state='done'] [data-for='done'],
  .island[data-state='stopped'] [data-for='stopped'] { opacity: 1; translate: 0 0; transition-delay: 0.16s; }

  .time { font-variant-numeric: tabular-nums; font-weight: 600; letter-spacing: 0.02em; }
  .text { overflow: hidden; text-overflow: ellipsis; color: #d9d7e4; }
  .text b { color: #fff; font-weight: 600; }

  .glyph { inline-size: 1.15em; block-size: 1.15em; border-radius: 50%; display: grid; place-items: center; font-size: 0.78em; font-weight: 800; flex: none; color: #0c0b11; }
  .glyph.working { background: #3b82f6; inline-size: 0.7em; block-size: 0.7em; box-shadow: 0 0 0 0 rgb(59 130 246 / 0.6); animation: pulse 1.6s ease-out infinite; }
  .glyph.done { background: #22c55e; }
  .glyph.stopped { background: #ef4444; }
  .art { inline-size: 1.5em; block-size: 1.5em; border-radius: 0.35em; flex: none; background: linear-gradient(135deg, #f472b6, #7c5cff 60%, #53e4ff); }
  .eq { display: flex; align-items: flex-end; gap: 0.14em; block-size: 0.9em; margin-inline-start: auto; flex: none; }
  .eq i { inline-size: 0.18em; block-size: 100%; border-radius: 1px; background: #f472b6; transform-origin: bottom; animation: eq 0.9s ease-in-out infinite alternate; }
  .eq i:nth-child(2) { animation-delay: -0.3s; } .eq i:nth-child(3) { animation-delay: -0.6s; } .eq i:nth-child(4) { animation-delay: -0.15s; }
  @keyframes eq { from { transform: scaleY(0.25); } }
  @media (prefers-reduced-motion: reduce) { .eq i { animation: none; transform: scaleY(0.6); } }
  @keyframes pulse { to { box-shadow: 0 0 0 0.6em rgb(59 130 246 / 0); } }

  .ask { flex-direction: column; align-items: flex-start; justify-content: center; gap: 0.15em; white-space: normal; right: 0; padding: 0.8em 3.4em 0.8em 1.1em; }
  .ask small { color: #a3a1b5; font-size: 0.8em; }
  .ask strong { font-weight: 600; }
  .ask .q { color: #e6e4ef; }
  .buttons { display: flex; gap: 0.5em; margin-block-start: 0.45em; align-self: stretch; margin-right: -2.3em; }
  .buttons button {
    flex: 1;
    font: inherit;
    font-size: 0.95em;
    padding: 0.45em 1em;
    border-radius: 999px;
    border: 0;
    color: #f3f3f6;
    background: #2a2934;
    cursor: pointer;
    transition: background 0.2s, transform 0.2s var(--spring);
  }
  .buttons button:hover { background: #363542; }
  .buttons button:active { transform: scale(0.96); }
  .buttons .allow { background: #7c5cff; color: #fff; }
  .buttons .allow:hover { background: #8d71ff; }

  .pip { position: absolute; inset-block-start: 0.2em; right: 0.55em; inline-size: 2.6em; block-size: 2.35em; }

  .sr { position: absolute; inline-size: 1px; block-size: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
</style>
