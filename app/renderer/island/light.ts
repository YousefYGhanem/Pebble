// Pip's light: the island is lit from inside. The colour says what goes on (the agent's state, the album, the accent),
// the place is Pip's (a song's light comes from its cover). Drawn on the island's canvas, so it costs nothing at rest.
import { BUMP_ROOM, islandLength, islandPath, type Box } from './draw'
import { Spring } from './spring'

export type RGB = [number, number, number]

const parsed = new Map<string, RGB>()
/** any CSS colour a theme may use (#hex, rgb(), a name) as numbers; the canvas reads it for us */
export function rgbOf(ctx: CanvasRenderingContext2D, color: string): RGB {
  const known = parsed.get(color)
  if (known) return known
  ctx.save()
  ctx.fillStyle = '#ffffff'
  ctx.fillStyle = color
  const c = String(ctx.fillStyle)
  ctx.restore()
  const rgb = (c[0] === '#' ? [1, 3, 5].map(i => parseInt(c.slice(i, i + 2), 16)) : (c.match(/[\d.]+/g) ?? [255, 255, 255]).slice(0, 3).map(Number)) as RGB
  parsed.set(color, rgb)
  return rgb
}

export class Light {
  readonly rgb = [new Spring(255), new Spring(255), new Spring(255)] as const
  /** 0–100 */
  readonly power = new Spring(0)
  /** from the island's centre */
  readonly x = new Spring(0)
  private get all() { return [...this.rgb, this.power, this.x] }
  get settled() { return this.all.every(s => s.settled) }

  aim(rgb: RGB, power: number, x: number) {
    rgb.forEach((v, i) => (this.rgb[i]!.target = v))
    this.power.target = power
    this.x.target = x
  }
  step(dt: number, speed: number) { for (const s of this.all) s.step(dt, 0.5 / speed, 1) }
  snap() { for (const s of this.all) { s.value = s.target; s.velocity = 0 } }
}

const rgbText = (light: Light) => light.rgb.map(s => Math.round(Math.max(0, Math.min(255, s.value)))).join(', ')

/** o.y: how far below the island's top the light sits */
export function drawLight(ctx: CanvasRenderingContext2D, b: Box, light: Light, o: { notch: boolean; y: number; strength: number }) {
  const power = (light.power.value / 100) * o.strength
  if (power < 0.01 || b.h < 14) return
  const c = rgbText(light)
  const x = b.x + b.w / 2 + light.x.value, y = b.y + Math.min(o.y, b.h), bottom = b.y + b.h
  ctx.save()
  islandPath(ctx, b, o.notch)
  ctx.clip()
  // the pool of light
  const pool = ctx.createRadialGradient(x, y, 0, x, y, 240)
  pool.addColorStop(0, `rgba(${c}, ${0.4 * power})`)
  pool.addColorStop(0.45, `rgba(${c}, ${0.13 * power})`)
  pool.addColorStop(1, `rgba(${c}, 0)`)
  ctx.fillStyle = pool
  ctx.fillRect(b.x - BUMP_ROOM, b.y - BUMP_ROOM, b.w + 2 * BUMP_ROOM, b.h + 2 * BUMP_ROOM)
  // what of it reaches the floor: a wide, low ellipse
  const reach = Math.min(70, b.h)
  ctx.save()
  ctx.translate(x, bottom)
  ctx.scale(Math.max(1, (b.w * 0.6) / reach), 1)
  const floor = ctx.createRadialGradient(0, 0, 0, 0, 0, reach)
  floor.addColorStop(0, `rgba(${c}, ${0.42 * power})`)
  floor.addColorStop(1, `rgba(${c}, 0)`)
  ctx.fillStyle = floor
  ctx.fillRect(-reach, -reach, reach * 2, reach + BUMP_ROOM)
  ctx.restore()
  // the edge catches it, brightest near Pip (twice as wide, clipped to the inside)
  const edge = ctx.createRadialGradient(x, y, 0, x, y, 280)
  edge.addColorStop(0, `rgba(${c}, ${Math.min(1, 1.1 * power)})`)
  edge.addColorStop(1, `rgba(${c}, 0)`)
  islandPath(ctx, b, o.notch)
  ctx.strokeStyle = edge
  ctx.lineWidth = 2
  ctx.stroke()
  ctx.restore()
}

/**
 * How long to wait (ms) between two frames of the running light: long enough to have moved about 4.5 px. Every frame of
 * the see-through window costs the same, whatever is drawn on it, so the small island, where the light is slow, gets
 * fewer. 14: still each frame of a 60 Hz screen; 22: every second one.
 */
export const lapWait = (length: number, period: number) => Math.min(22, Math.max(14, (4.5 * period) / length))

/**
 * Someone works: a light runs round the edge (lap: 0–1), a bright head with a tail that fades out. Strokes that end
 * near the head and start further and further back add up to an even fade.
 */
export function drawLap(ctx: CanvasRenderingContext2D, box: Box, light: Light, notch: boolean, lap: number, strength: number) {
  // just inside the outline: clipping every stroke to it instead costs several times as much
  const b = { x: box.x + 1, y: box.y + 1, w: box.w - 2, h: box.h - 2, r: Math.max(0, box.r - 1), bump: box.bump && { ...box.bump, r: box.bump.r - 1 } }
  const length = islandLength(b, notch), head = lap * length, tail = Math.min(length * 0.34, 420), n = 12
  ctx.save()
  ctx.lineWidth = 2
  islandPath(ctx, b, notch)
  ctx.strokeStyle = `rgba(${rgbText(light)}, ${0.2 * strength})`
  for (let i = 1; i <= n; i++) {
    const part = tail * (i / n) ** 1.5
    ctx.setLineDash([part, length - part])
    ctx.lineDashOffset = part - head + 16 * (1 - i / n) // not all quite at the head: a soft front
    ctx.stroke()
  }
  ctx.restore()
}
