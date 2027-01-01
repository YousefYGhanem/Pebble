import type { Mood } from '../../shared/pip'
import type { RGB } from './light'
import { rgbOf } from './light'
import { drawImageOutfit, heart, type PipLook } from './pip'

// Pip as a pearl: a glass ball lit from the upper left, sitting in a seat of the island (the seat's outline is the
// island's own: bump in draw.ts). The ball is painted pixel by pixel once for each colour and then reused, so he costs
// nothing at rest. size means the same as in pip.ts; the ball's radius comes from it.

export const PEARL_RADIUS = 0.64
/** from this radius (px) on he shows small details */
const BIG = 22
/** how far the seat reaches past the ball */
export const seatGap = (r: number) => (r < BIG ? 5.6 : 8)

export interface Tint {
  /** the colour he glows in */
  color: string
  /** nothing goes on: paler */
  calm?: boolean
  /** asleep: darker */
  dim?: boolean
}

const mix = (a: RGB, b: RGB, k: number) => a.map((v, i) => v + (b[i]! - v) * k) as RGB
const css = (c: RGB, a = 1) => `rgba(${c.map(Math.round).join(', ')}, ${a})`
const luma = (c: RGB) => (0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]) / 255

function hslOf([r, g, b]: RGB): RGB {
  const max = Math.max(r, g, b) / 255, min = Math.min(r, g, b) / 255, d = max - min, l = (max + min) / 2
  if (!d) return [0, 0, l]
  const h = max === r / 255 ? ((g - b) / 255 / d) % 6 : max === g / 255 ? (b - r) / 255 / d + 2 : (r - g) / 255 / d + 4
  return [(h * 60 + 360) % 360, d / (1 - Math.abs(2 * l - 1)), l]
}
function rgbFrom(h: number, s: number, l: number): RGB {
  const f = (n: number) => { const k = (n + (((h % 360) + 360) % 360) / 30) % 12; return 255 * (l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1))) }
  return [f(0), f(8), f(4)]
}

/** the second light that suits a hue: blue gets cyan, violet pink, amber rose, green lime, red orange */
const PARTNER: [hue: number, shift: number][] = [[0, 26], [30, -48], [150, -72], [218, -36], [256, 72], [335, 34], [360, 26]]
/** the four lights in the ball, from one colour: deep, main, bright, accent */
export function palette(color: RGB): [RGB, RGB, RGB, RGB] {
  const [h, s0, l] = hslOf(color), s = s0 < 0.12 ? s0 : Math.max(0.7, s0)
  const shift = PARTNER.reduce((a, b) => (Math.abs(b[0] - h) < Math.abs(a[0] - h) ? b : a))[1]
  return [rgbFrom(h, s, 0.17), rgbFrom(h, s, Math.max(0.5, Math.min(0.62, l))), rgbFrom(h, s, 0.84), rgbFrom(h + shift, s, 0.66)]
}

// ---------- the ball ----------
const fract = (x: number) => x - Math.floor(x)
const smooth = (a: number, b: number, x: number) => { const k = Math.max(0, Math.min(1, (x - a) / (b - a))); return k * k * (3 - 2 * k) }
function hash(x: number, y: number, z: number) {
  x = fract(x * 0.3183099 + 0.1) * 17; y = fract(y * 0.3183099 + 0.1) * 17; z = fract(z * 0.3183099 + 0.1) * 17
  return fract(x * y * z * (x + y + z))
}
function noise(x: number, y: number, z: number) {
  const a = Math.floor(x), b = Math.floor(y), c = Math.floor(z)
  const u = smooth(0, 1, x - a), v = smooth(0, 1, y - b), w = smooth(0, 1, z - c), m = (p: number, q: number, k: number) => p + (q - p) * k
  const layer = (k: number) => m(m(hash(a, b, k), hash(a + 1, b, k), u), m(hash(a, b + 1, k), hash(a + 1, b + 1, k), u), v)
  return m(layer(c), layer(c + 1), w)
}

/** The ball filling n x n pixels (RGBA, its edge smoothed). Plain maths, so it is testable and the same everywhere. */
export function paintPearl(n: number, color: RGB, body: RGB, o: { calm: boolean; dim: boolean; onLight: boolean }): Uint8ClampedArray<ArrayBuffer> {
  const out = new Uint8ClampedArray(n * n * 4), R = n / 2 - 1, unit = (c: RGB) => c.map(v => v / 255) as RGB
  const [, M, B, A] = palette(color).map(unit) as [RGB, RGB, RGB, RGB], W = unit(body), three = [M, A, B, M]
  const glow = o.calm ? 0.5 : 0.85, sheen = o.calm ? 0.24 : 0.3, lit = o.dim ? 0.5 : 1, edge = o.onLight ? 0.3 : 0.26
  for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) {
    const x = (i + 0.5 - n / 2) / R, y = -(j + 0.5 - n / 2) / R, r = Math.hypot(x, y), cover = Math.max(0, Math.min(1, (1 - r) * R + 0.5))
    if (!cover) continue
    const z = Math.sqrt(Math.max(0, 1 - r * r))
    const dif = Math.max(0, (-0.3 * x + 0.85 * y + 0.55 * z) / 1.056), low = Math.max(0, (0.15 * x - 0.95 * y + 0.2 * z) / 0.982), rim = (1 - z) ** 3
    const f = noise(x * 1.1, y * 1.1, z + 0.7) * 0.55 + noise(x * 2.233 + 7.1, y * 2.233 + 7.1, z * 2.03 + 8.5) * 0.3 + noise(x * 4.51 + 3.3, y * 4.51 + 3.3, z * 4.1 + 6.2) * 0.15
    const band = Math.sin((y * 1.6 + x * 0.7) * 2.6 + f * 5.5 + 2.2), at = fract(f * 1.5 + band * 0.16 + 0.62) * 3, k = Math.min(2, Math.floor(at)), kk = smooth(0, 1, at - k)
    const up = (1 - smooth(-0.95, 0.55, y + f * 0.35 - 0.15)) * glow, side = smooth(-0.6, 0.7, x + f * 0.5 - 0.2)
    // the window's reflection, turned a little
    const hx = 2 * z * x + 0.42, hy = 2 * z * y - 0.74, u = Math.abs(hx * 0.92 + hy * 0.39), v = Math.abs(hy * 0.92 - hx * 0.39)
    const shine = 0.36 * (1 - smooth(0.05, 0.36, u)) * (1 - smooth(0, 0.26, v)), p = (j * n + i) * 4
    for (let c = 0; c < 3; c++) {
      const w = W[c]!, tone = 0.3 + 0.7 * w, rainbow = three[k]![c]! + (three[k + 1]![c]! - three[k]![c]!) * kk
      let s = (w + (B[c]! * tone - w) * 0.3) * (0.7 + 0.34 * dif)
      s += ((rainbow * 0.62 + 0.38) * tone * (0.78 + 0.26 * dif) - s) * (sheen + 0.2 * band * (o.calm ? 0.7 : 1))
      s += (M[c]! + (A[c]! - M[c]!) * side - s) * up
      s = (s * (1 - edge * rim) + B[c]! * 0.3 * low ** 5 + shine) * lit
      out[p + c] = s * 255
    }
    out[p + 3] = cover * 255
  }
  return out
}

const painted = new Map<string, HTMLCanvasElement>()
function ball(px: number, tint: Tint, color: RGB, body: RGB, onLight: boolean): HTMLCanvasElement {
  const n = px <= 64 ? 64 : px <= 128 ? 128 : px <= 256 ? 256 : 512, key = [n, color, body, tint.calm, tint.dim, onLight].join()
  const known = painted.get(key)
  if (known) return known
  const c = document.createElement('canvas')
  c.width = c.height = n
  c.getContext('2d')!.putImageData(new ImageData(paintPearl(n, color, body, { calm: !!tint.calm, dim: !!tint.dim, onLight }), n, n), 0, 0)
  if (painted.size >= 16) painted.delete(painted.keys().next().value!) // album colours come and go
  painted.set(key, c)
  return c
}

// ---------- his face ----------
/**
 * Each eye is one brush stroke: start, bend and end (x, y), then how thick; last, how far his head tilts (1 = his
 * radius). All the same shape of numbers, so one look flows into the next.
 */
export const EYES: Record<Mood, number[]> = {
  idle: [0, -0.05, 0, 0, 0, 0.05, 0.13, 0], curious: [0, -0.065, 0, 0, 0, 0.065, 0.145, 0.1], focused: [0, -0.02, 0, 0.005, 0, 0.03, 0.13, 0],
  alert: [0, -0.075, 0, 0, 0, 0.075, 0.14, 0], happy: [-0.078, 0.045, 0, -0.115, 0.078, 0.045, 0.075, 0], sad: [-0.07, -0.035, 0.01, -0.03, 0.07, 0.045, 0.075, 0],
  sleepy: [-0.072, 0.01, 0, 0.07, 0.072, 0.01, 0.06, 0], dancing: [-0.078, 0.045, 0, -0.115, 0.078, 0.045, 0.075, 0],
  grumpy: [0, -0.05, 0, 0, 0, 0.05, 0.13, 0], love: [0, -0.05, 0, 0, 0, 0.05, 0.13, 0], dizzy: [0, -0.05, 0, 0, 0, 0.05, 0.13, 0]
}

/** The shadow he sits in and the light on the seat's lower lip: what makes him part of the island. */
export function drawSeat(ctx: CanvasRenderingContext2D, x: number, y: number, r: number, onLight: boolean) {
  const reach = r + seatGap(r), g = ctx.createRadialGradient(x, y, r * 0.9, x, y, reach)
  g.addColorStop(0, `rgba(0, 0, 0, ${onLight ? 0.2 : 0.62})`)
  g.addColorStop(1, 'rgba(0, 0, 0, 0)')
  ctx.save()
  ctx.fillStyle = g
  ctx.beginPath(); ctx.arc(x, y, reach, 0, Math.PI * 2); ctx.fill()
  ctx.strokeStyle = `rgba(255, 255, 255, ${onLight ? 0.7 : 0.14})`
  ctx.lineWidth = 1
  ctx.lineCap = 'round'
  ctx.beginPath(); ctx.arc(x, y, r + 2.6, Math.PI * 0.14, Math.PI * 0.86); ctx.stroke()
  ctx.restore()
}

export function drawPearl(ctx: CanvasRenderingContext2D, p: PipLook) {
  const r = p.size * PEARL_RADIUS, small = r < BIG, k = p.squash ?? 0, body = rgbOf(ctx, p.body), look = p.pearl!, onLight = !!look.onLight
  const glow = rgbOf(ctx, look.tint.color), eye = look.eye ?? EYES[p.mood], dancing = p.mood === 'dancing'
  const px = r * 2 * ctx.getTransform().d, bright = palette(glow)[2]
  ctx.save()
  ctx.translate(p.x, p.y + (dancing ? Math.sin(p.t * Math.PI * 4) * r * 0.05 : 0))
  ctx.rotate(eye[7]! + (dancing ? Math.sin(p.t * Math.PI * 2) * 0.1 : 0))
  ctx.scale((1 + k) * r, (1 - k) * r) // from here 1 is his radius
  ctx.imageSmoothingQuality = 'high'
  const paint = (t: Tint) => ctx.drawImage(ball(px, t, rgbOf(ctx, t.color), body, onLight), -1, -1, 2, 2)
  if (look.was && (look.fade ?? 1) < 1) { paint(look.was); ctx.globalAlpha = look.fade! }
  paint(look.tint)
  ctx.globalAlpha = 1
  const hat = HATTED.has(p.outfit ?? '') || !!p.outfitImage
  if (hat) { // its shadow on his head
    const g = ctx.createRadialGradient(0, -1.05, 0.2, 0, -1, 0.75)
    g.addColorStop(0, 'rgba(40, 20, 90, 0.34)'); g.addColorStop(1, 'rgba(20, 10, 50, 0)')
    ctx.save(); ctx.beginPath(); ctx.arc(0, 0, 1, 0, Math.PI * 2); ctx.clip(); ctx.fillStyle = g; ctx.fillRect(-1, -1, 2, 1.4); ctx.restore()
  }
  // dark eyes on a light ball, light ones on a dark ball
  const visor = rgbOf(ctx, p.visor), dark = luma(body) < 0.5
  const ink = Math.abs(luma(visor) - luma(body)) < 0.35 ? (dark ? mix(bright, [255, 255, 255], 0.5) : [20, 16, 34] as RGB) : visor
  face(ctx, p, eye, css(ink), small, !dark)
  if (p.outfitImage) drawImageOutfit(ctx, p.outfitImage, 2, 2)
  else if (p.outfit) { ctx.save(); if (hat && small) ctx.scale(1.08, 1.04); DRESS[p.outfit]?.(ctx, small, css(bright)); ctx.restore() }
  if (p.mood === 'sleepy') {
    ctx.fillStyle = css(onLight ? glow : bright, 0.9)
    for (const [size, x, y] of [[0.42, 0.74, -0.62], [0.3, 1.02, -0.94]] as const) { ctx.font = `700 ${size}px sans-serif`; ctx.fillText('z', x, y) }
  }
  ctx.restore()
}

function face(g: CanvasRenderingContext2D, p: PipLook, e: number[], ink: string, small: boolean, glint: boolean) {
  const z = small ? 2.4 : 2, gap = small ? 0.37 : 0.34, lx = p.lookX ?? 0, ly = p.lookY ?? 0
  g.lineCap = g.lineJoin = 'round'
  g.fillStyle = g.strokeStyle = ink
  for (const d of [-1, 1]) {
    const open = p.wink && d === 1 ? 0 : p.open
    g.save()
    g.translate(d * gap + lx * 0.14, -0.04 + ly * 0.09)
    if (p.mood === 'love') heart(g, 0, 0, 0.56 * (1 + Math.sin(p.t * 6) * 0.05), '#e8246f')
    else if (p.mood === 'dizzy') {
      g.lineWidth = small ? 0.09 : 0.06
      g.beginPath()
      for (let i = 0; i <= 44; i++) { const a = (i / 44) * 12 + p.t * 5 * d, q = (i / 44) * 0.26; g.lineTo(Math.cos(a) * q, Math.sin(a) * q) }
      g.stroke()
    } else {
      if (p.mood === 'grumpy') { // the upper lid slants down to the middle
        g.beginPath(); g.moveTo(-0.4, d > 0 ? 0.1 : -0.3); g.lineTo(0.4, d > 0 ? -0.3 : 0.1); g.lineTo(0.4, 0.5); g.lineTo(-0.4, 0.5); g.clip()
      }
      g.beginPath()
      g.moveTo(e[0]! * z * d, e[1]! * z * open)
      g.quadraticCurveTo(e[2]! * z * d, e[3]! * z, e[4]! * z * d, e[5]! * z * open)
      g.lineWidth = e[6]! * z * (0.35 + 0.65 * open)
      g.stroke()
      if (!small && glint && open > 0.8 && Math.abs(e[0]!) < 0.02 && p.mood !== 'grumpy') {
        g.fillStyle = 'rgba(255, 255, 255, 0.9)'
        g.beginPath(); g.arc(-0.035, e[1]! * z - 0.02, 0.042, 0, Math.PI * 2); g.fill()
      }
    }
    g.restore()
  }
  if (p.mood === 'grumpy') { g.lineWidth = small ? 0.1 : 0.07; for (const d of [-1, 1]) { g.beginPath(); g.moveTo(d * (gap - 0.15), -0.2); g.lineTo(d * (gap + 0.17), -0.35); g.stroke() } }
  if (p.mood === 'alert' && !p.outfit) { g.lineWidth = small ? 0.09 : 0.06; for (const d of [-1, 1]) { g.beginPath(); g.moveTo(d * gap - 0.11, -0.44); g.quadraticCurveTo(d * gap, -0.52, d * gap + 0.11, -0.44); g.stroke() } }
}

// ---------- outfits: drawn round a head of radius 1, lit from the upper left like him ----------
const HATTED = new Set(['cap', 'crown', 'witch', 'santa', 'party'])
type G = CanvasRenderingContext2D
const lin = (g: G, x0: number, y0: number, x1: number, y1: number, ...c: string[]) => { const q = g.createLinearGradient(x0, y0, x1, y1); c.forEach((v, i) => q.addColorStop(i / (c.length - 1), v)); return q }
const bead = (g: G, x: number, y: number, r: number, a: string, b: string) => { const q = g.createRadialGradient(x - r * 0.35, y - r * 0.4, 0, x, y, r * 1.1); q.addColorStop(0, a); q.addColorStop(1, b); g.fillStyle = q; g.beginPath(); g.arc(x, y, r, 0, Math.PI * 2); g.fill() }
/** points: [x, y] a line, [bend x, bend y, x, y] a curve */
const shape = (g: G, fill: CanvasGradient | string, ...pts: number[][]) => { g.fillStyle = fill; g.beginPath(); g.moveTo(pts[0]![0]!, pts[0]![1]!); for (const p of pts.slice(1)) p.length === 2 ? g.lineTo(p[0]!, p[1]!) : g.quadraticCurveTo(p[0]!, p[1]!, p[2]!, p[3]!); g.closePath(); g.fill() }
const DRESS: Record<string, (g: G, small: boolean, glow: string) => void> = {
 
  glasses(g, small) {
    const gap=small?.38:.35,r=small?.33:.31,gold=lin(g,-.7,-.4,.7,.3,'#fff0bd','#d9a93f','#8f6416');g.lineWidth=small?.085:.06;g.strokeStyle=gold
  for(const d of [-1,1]){g.fillStyle='rgba(255,255,255,.14)';g.beginPath();g.arc(d*gap,-.04,r,0,7);g.fill();g.stroke();g.beginPath();g.moveTo(d*(gap+r),-.1);g.lineTo(d*.97,-.2);g.stroke()}
  g.beginPath();g.moveTo(-gap+r*.96,-.1);g.quadraticCurveTo(0,-.19,gap-r*.96,-.1);g.stroke();g.strokeStyle='rgba(255,255,255,.75)';g.lineWidth=.035;for(const d of [-1,1]){g.beginPath();g.arc(d*gap,-.04,r*.7,3.5,4.3);g.stroke()}},
 
  cap(g) {
    g.rotate(-.1);const c=lin(g,-.8,-1.2,.7,-.3,'#7fb0ff','#2f6be6','#173f9e')
  shape(g,c,[-.93,-.4],[-.98,-1.16,0,-1.2],[.95,-1.16,.93,-.42],[0,-.66,-.93,-.4]);g.strokeStyle='rgba(10,30,90,.35)';g.lineWidth=.035;g.beginPath();g.moveTo(0,-1.18);g.quadraticCurveTo(.1,-.85,.02,-.56);g.moveTo(-.1,-1.18);g.quadraticCurveTo(-.55,-.95,-.56,-.48);g.stroke()
  shape(g,lin(g,0,-.6,.3,-.2,'#4d86f5','#16398f'),[-.1,-.56],[.55,-.62,.95,-.5],[1.5,-.42,1.5,-.22],[1.45,-.12,1.1,-.24],[.5,-.42,-.1,-.44]);bead(g,0,-1.19,.07,'#9cc2ff','#2a5fd0')},
 
  headphones(g, _small, glow) {
    g.lineCap='round';const m=lin(g,-1,-1.2,1,0,'#8f909c','#3a3b45','#22232a');g.strokeStyle=m;g.lineWidth=.15;g.beginPath();g.arc(0,-.02,1.07,Math.PI*1.07,Math.PI*1.93);g.stroke();g.strokeStyle='rgba(255,255,255,.4)';g.lineWidth=.03;g.beginPath();g.arc(0,-.02,1.11,Math.PI*1.2,Math.PI*1.55);g.stroke()
  for(const d of [-1,1]){g.fillStyle='#17181d';g.beginPath();g.roundRect(d*.95-.1,-.32,.2,.66,.1);g.fill();g.fillStyle=lin(g,0,-.3,0,.35,'#6d6e7a','#2b2c34');g.beginPath();g.roundRect(d*1.1-.13,-.27,.26,.56,.12);g.fill();g.fillStyle=glow;g.beginPath();g.roundRect(d*1.14-.025,-.11,.05,.24,.03);g.fill()}},
 
  crown(g, small) {
    g.translate(.06,.06);g.rotate(.1);const c=lin(g,-.5,-1.4,.5,-.7,'#fff3b8','#f0bb3c','#a86e12')
  shape(g,c,[-.56,-.78],[-.64,-1.2],[-.3,-1.0],[0,-1.38],[.3,-1.0],[.64,-1.2],[.56,-.78],[0,-.92,-.56,-.78]);g.strokeStyle='rgba(120,70,0,.35)';g.lineWidth=.04;g.beginPath();g.moveTo(-.57,-.86);g.quadraticCurveTo(0,-1.0,.57,-.86);g.stroke()
  bead(g,-.64,-1.22,.075,'#fff','#e8a92e');bead(g,0,-1.4,.085,'#fff','#e8a92e');bead(g,.64,-1.22,.075,'#fff','#e8a92e');if(!small)bead(g,0,-1.03,.075,'#ffb3d2','#d01e6a')},
 
  witch(g, small) {
    g.rotate(-.08);const c=lin(g,-.5,-1.5,.6,-.6,'#9a74e0','#5a34a6','#2c1560')
  shape(g,c,[-.58,-.72],[-.42,-1.2,-.1,-1.5],[.15,-1.72,.62,-1.5],[.3,-1.46,.3,-1.3],[.46,-1.0,.58,-.74],[0,-.6,-.58,-.72])
  shape(g,lin(g,-1,-.9,1,-.5,'#8a63d6','#4a2892','#25114f'),[-1.22,-.6],[-.9,-.9,-.5,-.82],[0,-.72,.5,-.82],[.9,-.9,1.22,-.6],[.6,-.5,0,-.5],[-.6,-.5,-1.22,-.6])
  shape(g,'#1a0d38',[-.54,-.82],[0,-.68,.54,-.82],[.48,-.97],[0,-.83,-.48,-.97]);if(!small){g.strokeStyle='#f3bf45';g.lineWidth=.045;g.strokeRect(-.09,-.9,.18,.15)}},
 
  santa(g) {
    const c=lin(g,-.6,-1.5,.8,-.5,'#ff7a70','#dc2f35','#8c0f1f')
  shape(g,c,[-.74,-.68],[-.6,-1.45,.15,-1.5],[.95,-1.5,1.16,-.78],[1.1,-.66,1.0,-.72],[.86,-1.02,.62,-1.06],[.74,-.9,.74,-.68],[0,-.86,-.74,-.68]);g.strokeStyle='rgba(90,0,15,.3)';g.lineWidth=.04;g.beginPath();g.moveTo(.62,-1.06);g.quadraticCurveTo(.4,-1.2,.12,-1.18);g.stroke()
  g.strokeStyle=lin(g,0,-.95,0,-.5,'#ffffff','#cfd3e6');g.lineWidth=.25;g.lineCap='round';g.beginPath();g.moveTo(-.74,-.6);g.quadraticCurveTo(0,-.88,.74,-.6);g.stroke();bead(g,1.09,-.66,.17,'#fff','#c3c8de')},
 
  party(g, small) {
    g.translate(.05,.04);g.rotate(.12);g.save();g.beginPath();g.moveTo(-.46,-.8);g.lineTo(0,-1.52);g.lineTo(.46,-.8);g.quadraticCurveTo(0,-.94,-.46,-.8);g.closePath();g.fillStyle=lin(g,-.4,-1.2,.45,-.8,'#b49bff','#7a4dff','#4320b0');g.fill();g.clip()
  g.lineWidth=small?.16:.1;for(const [i,k] of (small?['#ffd45e','#ff7cc0']:['#ffd45e','#ff7cc0','#5fe3ff']).entries()){g.strokeStyle=k;g.beginPath();g.moveTo(-.6,-.86-i*(small?.34:.24));g.lineTo(.6,-1.1-i*(small?.34:.24));g.stroke()}g.restore();bead(g,0,-1.52,.12,'#fff6c9','#f0ab2a')}}
