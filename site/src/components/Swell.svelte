<script lang="ts">
  import { BUMP_ROOM, bumpOutline } from '../../../app/renderer/island/draw'
  import { seatGap } from '../../../app/renderer/island/pearl'
  import { pearlRadius } from './PipCanvas.svelte'

  // The island's body: the app's own outline, which swells round Pip (the .pip next to it), filled with --fill.
  // It follows the island while it changes size; only then is it worked out again.
  let { scale, lap = false }: {
    /** the scale of the Pip it seats */
    scale: number
    /** someone works: a light runs round the edge */
    lap?: boolean
  } = $props()

  let el: HTMLElement
  let d = $state('')
  $effect(() => {
    const island = el.parentElement!, pip = island.querySelector<HTMLElement>('.pip')!
    const fit = () => {
      const w = island.clientWidth, h = island.clientHeight, r = pearlRadius(pip.clientWidth, pip.clientHeight, scale)
      if (!w || !r) return
      // (getBoundingClientRect would count the page's own transforms)
      const at = { x: pip.offsetLeft + pip.offsetWidth / 2, y: h < pip.offsetHeight * 2 ? h / 2 : pip.offsetTop + pip.offsetHeight / 2 }
      const p = bumpOutline({ x: BUMP_ROOM, y: BUMP_ROOM, w, h, r: parseFloat(getComputedStyle(island).borderTopLeftRadius) || 0,
        bump: { x: at.x + BUMP_ROOM, y: at.y + BUMP_ROOM, r: r + seatGap(r), k: r * 0.95 } }, false)
      let path = ''
      for (let i = 0; i < p.length; i += 2) path += `${i ? 'L' : 'M'}${p[i]!.toFixed(1)} ${p[i + 1]!.toFixed(1)}`
      d = path + 'Z'
    }
    const ro = new ResizeObserver(fit)
    ro.observe(island)
    return () => ro.disconnect()
  })
</script>

<span class="swell" bind:this={el} aria-hidden="true">
  <span class="fill" style:clip-path="path('{d}')"></span>
  <svg><path {d} />{#if lap}{#each [26, 15, 6] as len (len)}<path class="lap" {d} pathLength="100" stroke-dasharray="{len} {100 - len}" style="--len: {len}" />{/each}{/if}</svg>
</span>

<style>
  /* physical on purpose: the outline is drawn from the left. 12 px: BUMP_ROOM */
  .swell, .fill, svg { position: absolute; top: 0; left: 0; inline-size: 100%; block-size: 100%; pointer-events: none; }
  .swell { top: -12px; left: -12px; inline-size: calc(100% + 24px); block-size: calc(100% + 24px); }
  .fill { background: var(--fill); }
  path { fill: none; stroke: var(--rim, rgb(255 255 255 / 0.11)); }
  .lap { stroke: #7db0ff; stroke-width: 1.6; stroke-linecap: round; opacity: 0.45; animation: lap 2.8s linear infinite; }
  /* every piece ends at the light's head */
  @keyframes lap { from { stroke-dashoffset: var(--len); } to { stroke-dashoffset: calc(var(--len) - 100); } }
  @media (prefers-reduced-motion: reduce) { .lap { animation: none; } }
</style>
