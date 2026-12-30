<script lang="ts">
  import type { Feature } from '../../content/types'
  import Icon from '../components/Icon.svelte'
  import PipCanvas from '../components/PipCanvas.svelte'
  import { ticker } from './ticker.svelte'

  // Pip does what you ask: your message, a light round the edge while he thinks, what he did (with Undo), then a card
  // before he stops something. Everything keeps its place from the start, so the page below never moves.
  let { f }: { f: Feature } = $props()
  const word = $derived(Object.fromEntries((f.chips ?? []).map(c => [c.id, c.label])))
  const tick = ticker(1400)
  const STEPS = 10 // 0 you, 1 thinks, 2 answer, 3–4 what he did, 5 you, 6 thinks, 7 asks, 8 done, 9 a pause
  const step = $derived(tick.n % STEPS)
  const thinks = $derived(step === 1 || step === 6)
  let undone = $state(false)
  let choice = $state<'yes' | 'no' | null>(null)
  $effect(() => { if (step === 0) { undone = false; choice = null } })
  const settled = $derived(choice !== null || step >= 8)
</script>

<div class="acts" class:thinks use:tick.watch>
  <div class="head"><span class="pip"><PipCanvas mood={thinks ? 'focused' : step === 7 && !settled ? 'alert' : 'happy'} scale={0.6} /></span><b>Pip</b></div>
  <p class="you on">{word.you}</p>
  <p class="say" class:on={step >= 2}>{word.pip}</p>
  <div class="did" class:on={step >= 3} class:undone inert={step < 3}>
    <span class="ic"><Icon name={undone ? 'undo' : 'check'} size={14} /></span>{word.reminder}
    {#if undone}<small>{word.undone}</small>{:else}<button type="button" class="quiet" onclick={() => (undone = true)}>{word.undo}</button>{/if}
  </div>
  <div class="did" class:on={step >= 4}><span class="ic"><Icon name="check" size={14} /></span>{word.music}</div>
  <p class="you" class:on={step >= 5}>{word.you2}</p>
  <div class="last">
    <div class="did card" class:on={step >= 7 && !settled} inert={step < 7 || settled}>
      {word.ask}
      <button type="button" class="yes" onclick={() => (choice = 'yes')}>{word.yes}</button>
      <button type="button" class="quiet" onclick={() => (choice = 'no')}>{word.no}</button>
    </div>
    <div class="did" class:on={step >= 7 && settled}><span class="ic"><Icon name={choice === 'no' ? 'timer' : 'check'} size={14} /></span>{choice === 'no' ? word.kept : word.stopped}</div>
  </div>
</div>

<style>
  @property --lap { syntax: '<angle>'; inherits: false; initial-value: 0deg; }
  .acts {
    position: relative; display: flex; flex-direction: column; align-items: flex-start; gap: 0.6rem;
    padding: 1rem 1.1rem 1.2rem; border-radius: 1.6rem; font-size: 0.95rem;
    background:
      radial-gradient(18rem 12rem at 88% 0%, rgb(124 92 255 / 0.34), transparent 70%),
      radial-gradient(70% 5rem at 60% 100%, rgb(124 92 255 / 0.2), transparent 75%),
      linear-gradient(180deg, #17161f, #0c0b11);
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.07), 0 18px 50px -12px rgb(0 0 0 / 0.8);
  }
  /* the light that runs round the edge while he thinks: a 2px ring cut out of a turning gradient */
  .acts::after {
    content: ''; position: absolute; inset: 0; border-radius: inherit; padding: 2px; pointer-events: none;
    background: conic-gradient(from var(--lap), transparent 60%, #7c5cff 85%, #b9a8ff 99%, transparent);
    mask: linear-gradient(#000 0 0) content-box exclude, linear-gradient(#000 0 0);
    opacity: 0; transition: opacity 0.4s;
  }
  .thinks::after { opacity: 1; animation: lap 1.8s linear infinite; }
  @keyframes lap { to { --lap: 360deg; } }
  @media (prefers-reduced-motion: reduce) { .thinks::after { animation: none; } }

  .head { display: flex; align-items: center; gap: 0.6rem; align-self: stretch; }
  .head .pip { order: 2; margin-inline-start: auto; inline-size: 2.8rem; block-size: 2.4rem; }
  p { margin: 0; }
  p, .did { max-inline-size: 100%; line-height: 1.45; opacity: 0; translate: 0 0.5rem; visibility: hidden; transition: opacity 0.35s, translate 0.5s var(--spring), visibility 0s 0.35s; }
  .on { opacity: 1; translate: 0 0; visibility: visible; transition-delay: 0s; }
  .you { align-self: flex-end; padding: 0.55rem 0.95rem; border-radius: 1.1rem; border-end-end-radius: 0.35rem; color: #fff; background: rgb(124 92 255 / 0.42); }
  .did { display: inline-flex; flex-wrap: wrap; align-items: center; gap: 0.5rem; min-block-size: 2.4rem; padding: 0.3rem 0.85rem; border-radius: 0.8rem; background: rgb(255 255 255 / 0.06); color: #e6e4ef; }
  .did.undone { color: var(--muted); }
  .did small { color: var(--muted); }
  .ic { display: grid; color: #22c55e; }
  .undone .ic { color: var(--muted); }
  .last { display: grid; justify-items: start; }
  .last > * { grid-area: 1 / 1; }
  button { font: inherit; font-size: 0.88rem; min-block-size: 1.8rem; padding: 0.2rem 0.8rem; border: 0; border-radius: 999px; cursor: pointer; color: #fff; }
  .yes { background: var(--accent); }
  .quiet { background: none; color: var(--muted); }
  .quiet:hover { color: #fff; background: rgb(255 255 255 / 0.08); }
  button:focus-visible { outline: 2px solid var(--lavender); outline-offset: 2px; }
</style>
