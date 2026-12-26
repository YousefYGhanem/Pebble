<script lang="ts">
  // A number that changes: only the digits that differ roll, up when it grows and down when it shrinks.
  // Not for a clock that counts seconds: a roll every second costs 7% of a core at 360 Hz.
  import { swap } from '../motion'
  let { text }: { text: string } = $props()
  // Arabic letters join, so words are never cut into cells
  const cells = $derived(/[\u0620-\u064A]/.test(text) ? [text] : [...text])
  const value = (s: string) => Number(s.replace(/\D/g, ''))
  let last = ''
  const dir = $derived.by(() => { const d = value(text) >= value(last) ? 1 : -1; last = text; return d })
</script>

<!-- keyed from the right: 9 → 10 keeps the ones in their place -->
<span class="sr-only">{text}</span><span class="num" aria-hidden="true">{#each cells as c, i (cells.length - i)}<span class="cell">{#key c}<span in:swap={{ from: 0.2 * dir }} out:swap={{ from: -0.2 * dir }}>{c}</span>{/key}</span>{/each}</span>

<style>
  .num { display: inline-flex; direction: ltr; unicode-bidi: isolate; font-variant-numeric: tabular-nums; }
  .cell { display: inline-grid; }
  .cell > span { grid-area: 1 / 1; white-space: pre; }
</style>
