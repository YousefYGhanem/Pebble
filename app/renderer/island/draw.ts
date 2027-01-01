// Canvas drawing for the island: its outline and the split pill. Pip is drawn in pip.ts.

export interface Box {
  x: number; y: number; w: number; h: number; r: number
  /** Pip's seat: the outline swells round this circle (k: how softly the two flow together) */
  bump?: { x: number; y: number; r: number; k: number }
}

/** how far a bump can reach past the island (px) */
export const BUMP_ROOM = 12

const outlines = new WeakMap<Box, number[]>()
/** The outline with its bump as points (x, y, x, y ...), from the same start and the same way round as islandPath. */
export function bumpOutline(b: Box, notch: boolean): number[] {
  const known = outlines.get(b)
  if (known) return known
  const { x, y, w, h } = b, c = b.bump!, out: number[] = []
  const r = Math.max(0, Math.min(b.r, b.w / 2, notch ? b.h : b.h / 2)), ear = notch ? Math.max(0, Math.min(10, h / 3, w / 8)) : 0
  /** a point of the plain outline, pushed out along (nx, ny) to where the box and the circle have melted together */
  const put = (px: number, py: number, nx: number, ny: number) => {
    const melted = (t: number) => {
      const d = Math.hypot(px + nx * t - c.x, py + ny * t - c.y) - c.r, m = Math.max(c.k - Math.abs(t - d), 0) / c.k
      return Math.min(t, d) - m * m * c.k * 0.25
    }
    let t = 0
    if (melted(0) < -0.01) {
      let hi = c.r + c.k
      for (let i = 0; i < 12; i++) { const mid = (t + hi) / 2; if (melted(mid) < 0) t = mid; else hi = mid }
      if (notch) t *= Math.max(0, Math.min(1, (py - y - ear) / 6)) // the notch hangs from the screen's edge
    }
    out.push(px + nx * t, py + ny * t)
  }
  const near = c.r + c.k
  /** a straight edge: points only where the bump is */
  const edge = (x0: number, y0: number, x1: number, y1: number, nx: number, ny: number) => {
    const len = Math.hypot(x1 - x0, y1 - y0)
    put(x0, y0, nx, ny)
    if (len < 0.5) return
    const ux = (x1 - x0) / len, uy = (y1 - y0) / len, at = (c.x - x0) * ux + (c.y - y0) * uy
    for (let s = Math.max(1.5, at - near); s < Math.min(len, at + near); s += 1.5) put(x0 + ux * s, y0 + uy * s, nx, ny)
    put(x1, y1, nx, ny)
  }
  const corner = (cx: number, cy: number, from: number, turn: number) => {
    const n = Math.max(2, Math.ceil(r / 1.2))
    for (let i = 1; i < n; i++) { const a = from + (turn * i) / n; put(cx + Math.cos(a) * r, cy + Math.sin(a) * r, Math.cos(a), Math.sin(a)) }
  }
  const Q = Math.PI / 2
  if (!notch) {
    edge(x + r, y, x + w - r, y, 0, -1); corner(x + w - r, y + r, -Q, Q)
    edge(x + w, y + r, x + w, y + h - r, 1, 0); corner(x + w - r, y + h - r, 0, Q)
    edge(x + w - r, y + h, x + r, y + h, 0, 1); corner(x + r, y + h - r, Q, Q)
    edge(x, y + h - r, x, y + r, -1, 0); corner(x + r, y + r, Math.PI, Q)
  } else {
    const earAt = (q: number, side: -1 | 1) => { const ex = side < 0 ? x : x + w; out.push(ex + side * ear * (1 - q) ** 2, y + ear * q * q) }
    for (let i = 0; i < 8; i++) earAt(i / 8, -1)
    edge(x, y + ear, x, y + h - r, -1, 0); corner(x + r, y + h - r, Math.PI, -Q)
    edge(x + r, y + h, x + w - r, y + h, 0, 1); corner(x + w - r, y + h - r, Q, -Q)
    edge(x + w, y + h - r, x + w, y + ear, 1, 0)
    for (let i = 7; i >= 0; i--) earAt(i / 8, 1)
  }
  outlines.set(b, out)
  return out
}

/**
 * Notch: flows out of the top edge with two small inward curves ("ears"), round only at the bottom (like a MacBook
 * notch). Floating: a pill of its own, round all round (like the iPhone's Dynamic Island).
 */
export function islandPath(ctx: CanvasRenderingContext2D, b: Box, notch: boolean) {
  ctx.beginPath()
  if (b.bump) {
    const p = bumpOutline(b, notch)
    for (let i = 0; i < p.length; i += 2) ctx.lineTo(p[i]!, p[i + 1]!)
    ctx.closePath()
    return
  }
  const r = Math.max(0, Math.min(b.r, b.h, b.w / 2))
  if (!notch) { ctx.roundRect(b.x, b.y, b.w, b.h, Math.min(r, b.h / 2)); return }
  const ear = Math.max(0, Math.min(10, b.h / 3, b.w / 8))
  const { x, y, w, h } = b
  ctx.moveTo(x - ear, y)
  ctx.quadraticCurveTo(x, y, x, y + ear)
  ctx.lineTo(x, y + h - r)
  ctx.arcTo(x, y + h, x + r, y + h, r)
  ctx.lineTo(x + w - r, y + h)
  ctx.arcTo(x + w, y + h, x + w, y + h - r, r)
  ctx.lineTo(x + w, y + ear)
  ctx.quadraticCurveTo(x + w, y, x + w + ear, y)
  ctx.closePath()
}

/** How long that outline is (a line that runs round it must meet its own tail). */
export function islandLength(b: Box, notch: boolean): number {
  if (b.bump) {
    const p = bumpOutline(b, notch)
    return p.reduce((sum, v, i) => (i % 2 ? sum : sum + Math.hypot(v - p.at(i - 2)!, p[i + 1]! - p.at(i - 1)!)), 0)
  }
  const r = Math.max(0, Math.min(b.r, b.h, b.w / 2))
  if (!notch) { const q = Math.min(r, b.h / 2); return 2 * (b.w + b.h) - 8 * q + 2 * Math.PI * q }
  const ear = Math.max(0, Math.min(10, b.h / 3, b.w / 8))
  // both sides, the bottom with its two corners, the two ears (a quarter curve is 1.623 times its leg), the top
  return 2 * (b.h - ear - r) + (b.w - 2 * r) + Math.PI * r + 2 * 1.6232 * ear + b.w + 2 * ear
}

/** edge: "r, g, b" of a thin rim and a faint sheen on top, so the island reads as glass rather than a flat cut-out */
export function drawIsland(ctx: CanvasRenderingContext2D, b: Box, o: { notch: boolean; fill: string; alpha: number; shadow: boolean; edge?: string }) {
  if (b.w < 1 || b.h < 0.5) return
  ctx.save()
  // a plain shape's blurred shadow is cheap, a bumpy one's is not: the plain island casts it and the bump goes on top
  // (see-through, the two would show where they overlap)
  const plain = o.shadow && !!b.bump && o.alpha === 1
  islandPath(ctx, plain ? { ...b, bump: undefined } : b, o.notch)
  if (o.shadow) { ctx.shadowColor = 'rgba(0,0,0,0.35)'; ctx.shadowBlur = 18; ctx.shadowOffsetY = 4 }
  ctx.globalAlpha = o.alpha
  ctx.fillStyle = o.fill
  ctx.fill()
  if (plain) { ctx.shadowColor = 'transparent'; islandPath(ctx, b, o.notch); ctx.fill() }
  ctx.restore()
  if (!o.edge || b.h < 8) return
  ctx.save()
  islandPath(ctx, b, o.notch)
  ctx.clip()
  const sheen = ctx.createLinearGradient(0, b.y, 0, b.y + Math.min(b.h, 60) * 0.6)
  sheen.addColorStop(0, `rgba(${o.edge}, 0.07)`)
  sheen.addColorStop(1, `rgba(${o.edge}, 0)`)
  ctx.fillStyle = sheen
  ctx.fillRect(b.x - BUMP_ROOM, b.y - BUMP_ROOM, b.w + 2 * BUMP_ROOM, b.h + 2 * BUMP_ROOM)
  // the rim: drawn twice as wide and clipped to the inside, so it is a crisp 1 px line within the shape
  islandPath(ctx, b, o.notch)
  const rim = ctx.createLinearGradient(0, b.y, 0, b.y + b.h)
  rim.addColorStop(0, `rgba(${o.edge}, 0.22)`)
  rim.addColorStop(1, `rgba(${o.edge}, 0.08)`)
  ctx.strokeStyle = rim
  ctx.lineWidth = 2
  ctx.stroke()
  ctx.restore()
}

/**
 * The split pill: a second small island left of the main one, for a second activity (an agent while music plays).
 * While working a line runs round the inside (a dash as long as the whole way round, so it loops without a jump);
 * done: the line closes all the way round and a tick shows.
 */
export function drawSplitPill(ctx: CanvasRenderingContext2D, b: Box, o: { fill: string; alpha: number; color: string; t: number; done: boolean }) {
  if (b.w < 2) return
  ctx.save()
  ctx.globalAlpha = o.alpha
  ctx.fillStyle = o.fill
  ctx.beginPath()
  ctx.roundRect(b.x, b.y, b.w, b.h, b.h / 2)
  ctx.fill()
  ctx.globalAlpha = Math.min(1, b.w / 30)
  const inset = 5
  if (b.h - inset * 2 < 4 || b.w - inset * 2 < 4) { ctx.restore(); return } // too small for the ring (it is tucking away)
  ctx.beginPath()
  ctx.roundRect(b.x + inset, b.y + inset, b.w - inset * 2, b.h - inset * 2, (b.h - inset * 2) / 2)
  ctx.strokeStyle = o.color
  ctx.lineWidth = 2.5
  ctx.lineCap = 'round'
  if (!o.done) {
    const length = 2 * (b.w - b.h) + Math.PI * (b.h - inset * 2) // about the way round
    ctx.setLineDash([length * 0.3, length * 0.7])
    ctx.lineDashOffset = -o.t * length * 0.9
  }
  ctx.stroke()
  if (o.done) {
    const cx = b.x + b.w / 2, cy = b.y + b.h / 2
    ctx.setLineDash([])
    ctx.beginPath()
    ctx.moveTo(cx - 5, cy)
    ctx.lineTo(cx - 1.5, cy + 3.5)
    ctx.lineTo(cx + 5, cy - 4)
    ctx.stroke()
  }
  ctx.restore()
}
