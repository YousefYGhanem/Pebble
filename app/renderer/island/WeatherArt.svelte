<script lang="ts">
  // The weather as a small picture, from the weather connector's own sign (☀️ ⛅ 🌫️ 🌧️ ❄️ 🌦️ ⛈️). It moves in slow
  // steps: a smooth endless animation would repaint the see-through window at the screen's full rate.
  let { icon }: { icon: string } = $props()
  const has = (s: string) => [...s].some(c => icon.includes(c))
  const sun = $derived(has('☀⛅🌦')), cloud = $derived(!has('☀')), rain = $derived(has('🌧🌦⛈')), snow = $derived(has('❄')), bolt = $derived(has('⛈')), fog = $derived(has('🌫'))
</script>

<svg viewBox="0 0 120 70" preserveAspectRatio="xMidYMin meet" aria-hidden="true">
  {#if sun}<circle class="sun" cx={cloud ? 86 : 78} cy={cloud ? 22 : 32} r={cloud ? 14 : 19} />{/if}
  {#if rain || snow}<g class={snow ? 'snow' : 'rain'}><path d="M58 48l-3 9 M72 48l-3 9 M86 48l-3 9 M100 48l-3 9" /></g>{/if}
  {#if bolt}<path class="bolt" d="M82 44l-8 12h7l-4 11 13-16h-8l5-7z" />{/if}
  {#if fog}<path class="fog" d="M48 54h52 M56 62h40" />{/if}
  {#if cloud}<path class="cloud" d="M54 48a11 11 0 0 1 1-22 17 17 0 0 1 32-3 12.500 12.500 0 0 1 5 25z" />{/if}
</svg>

<style>
  svg { position: absolute; inset: 0; width: 100%; height: 70px; }
  .sun { fill: #ffd27a; }
  .cloud { fill: #f1f5fb; animation: drift 6s steps(12, jump-none) infinite alternate; }
  .rain, .snow, .fog { fill: none; stroke: #bcd8ff; stroke-width: 2.4; stroke-linecap: round; }
  .rain { animation: fall 1s steps(8, jump-none) infinite; }
  .snow { stroke: #fff; stroke-dasharray: 0.1 5; stroke-width: 3.4; animation: fall 3s steps(16, jump-none) infinite; }
  .fog { stroke: #ffffff8c; }
  .bolt { fill: #ffd27a; }
  @keyframes drift { from { transform: translateX(-3px); } to { transform: translateX(3px); } }
  @keyframes fall { from { transform: translate(2px, -6px); opacity: 0; } 40% { opacity: 1; } to { transform: translate(-1px, 5px); opacity: 0; } }
  @media (prefers-reduced-motion: reduce) { .cloud, .rain, .snow { animation: none; } }
</style>
