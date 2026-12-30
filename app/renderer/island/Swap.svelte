<script lang="ts">
  // An icon that turns into another (play and pause, copy and done): they cross instead of jumping.
  import { swap } from '../motion'
  import Icon from './Icon.svelte'
  let { name, size = 14 }: { name: string; size?: number } = $props()
</script>

<span class="swap">{#key name}<span in:swap={{ scale: 0.3 }} out:swap={{ scale: 0.3 }}><Icon {name} {size} /></span>{/key}</span>

<style>
  .swap { display: inline-grid; place-items: center; }
  .swap > span { grid-area: 1 / 1; display: grid; }
</style>
