<script lang="ts">
  // A small dotted globe that turns while Pip thinks or reads. 15 frames a second: at the screen's own rate it would
  // repaint the see-through island hundreds of times a second.
  let { size = 22 }: { size?: number } = $props()
  const N = 64
  function globe(canvas: HTMLCanvasElement) {
    const x = canvas.getContext('2d')!, k = canvas.width / 44
    const still = !!canvas.closest('.reduced')
    const color = getComputedStyle(canvas).color
    const draw = () => {
      x.setTransform(k, 0, 0, k, 0, 0)
      x.clearRect(0, 0, 44, 44)
      x.fillStyle = color
      const turn = still ? 0.6 : performance.now() / 700
      for (let i = 0; i < N; i++) {
        const y = 1 - ((i + 0.5) * 2) / N, r = Math.sqrt(1 - y * y), a = i * 2.39996 + turn, near = (Math.sin(a) * r + 1) / 2
        x.globalAlpha = 0.18 + 0.82 * near
        x.beginPath(); x.arc(22 + Math.cos(a) * r * 18, 22 + y * 18, 0.7 + near * 1.5, 0, 7); x.fill()
      }
    }
    draw()
    const timer = still ? undefined : setInterval(draw, 66)
    return { destroy: () => clearInterval(timer) }
  }
</script>

<canvas width={size * 2} height={size * 2} style:width="{size}px" style:height="{size}px" aria-hidden="true" use:globe></canvas>

<style>
  canvas { position: static; flex: none; color: var(--accent-text); }
</style>
