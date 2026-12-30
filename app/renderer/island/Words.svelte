<script lang="ts">
  // The line sung now: its words light up one after the other. Players only give the time of each line, so a word's
  // moment is worked out from its place in the line. Each word fades once (no endless animation to repaint).
  let { text, elapsed, length, playing }: { text: string; /** ms into the line */ elapsed: number; /** ms until the next line */ length: number; playing: boolean } = $props()
  const words = $derived(text.split(/\s+/).filter(Boolean))
  const starts = $derived.by(() => {
    // a long pause after the line is not sung: at most about 90 ms a letter
    const total = Math.max(1, text.length), span = Math.min(length * 0.88, total * 90)
    let at = 0
    return words.map(w => { const s = (at / total) * span; at += w.length + 1; return s })
  })
  // svelte-ignore state_referenced_locally
  const began = elapsed // where the line was when it came up: the animation counts on from there
</script>

<span class:paused={!playing}>{#each words as w, i (i)}<span class="w" style:animation-delay="{Math.round(starts[i]! - began)}ms">{w}</span>{' '}{/each}</span>

<style>
  .w { unicode-bidi: normal; animation: sung 0.32s steps(8) both; } /* in steps: a smooth fade repaints at the full rate of a 360 Hz screen */
  .paused .w { animation-play-state: paused; }
  @keyframes sung { from { opacity: 0.42; } to { opacity: 1; } }
</style>
