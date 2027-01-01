import { test, expect } from 'vitest'
import { bumpOutline, islandLength, type Box } from '../app/renderer/island/draw'
import { paintPearl, palette } from '../app/renderer/island/pearl'

const pill: Box = { x: 0, y: 8, w: 342, h: 34, r: 17 }
const points = (b: Box, notch = false) => { const p = bumpOutline(b, notch); return Array.from({ length: p.length / 2 }, (_, i) => [p[i * 2]!, p[i * 2 + 1]!] as const) }

test('the outline swells round Pip and stays the plain island elsewhere', () => {
  for (const x of [171, 28, 316]) {
    const p = points({ ...pill, bump: { x, y: 25, r: 20, k: 13 } })
    expect(p.flat().every(Number.isFinite)).toBe(true)
    expect(p.every(([a, b]) => Math.hypot(a - x, b - 25) >= 19.9)).toBe(true) // his seat is all inside
    const top = Math.min(...p.map(q => q[1]))
    expect(top).toBeLessThan(5.1)
    expect(top).toBeGreaterThan(-1) // a swell, not a balloon
    expect(p.filter(([a]) => Math.abs(a - x) > 45 && a > 20 && a < 320).every(([, b]) => Math.abs(b - 8) < 0.01 || Math.abs(b - 42) < 0.01)).toBe(true)
  }
})

test('far from every edge the bump changes nothing, so the light that runs round keeps its length', () => {
  const page: Box = { x: 0, y: 0, w: 680, h: 290, r: 30 }
  expect(islandLength({ ...page, bump: { x: 340, y: 140, r: 30, k: 20 } }, false)).toBeCloseTo(islandLength(page, false), 0)
  expect(islandLength({ ...page, bump: { x: 340, y: 140, r: 30, k: 20 } }, true)).toBeCloseTo(islandLength(page, true), 0)
})

test('the notch never grows past the top of the screen', () => {
  const p = points({ x: 0, y: 0, w: 180, h: 32, r: 16, bump: { x: 90, y: 16, r: 20, k: 13 } }, true)
  expect(Math.min(...p.map(q => q[1]))).toBe(0)
  expect(Math.max(...p.map(q => q[1]))).toBeGreaterThan(35)
})

test('the pearl: a round ball in the colour it is given; a grey theme stays grey', () => {
  const n = 64, px = paintPearl(n, [59, 130, 246], [236, 233, 246], { calm: false, dim: false, onLight: false })
  const at = (x: number, y: number) => [...px.slice((y * n + x) * 4, (y * n + x) * 4 + 4)]
  expect(at(0, 0)[3]).toBe(0)
  expect(at(32, 32)[3]).toBe(255)
  const [r, , b] = at(28, 54) // his lower half glows blue
  expect(b!).toBeGreaterThan(r! + 60)
  for (const c of palette([128, 128, 128])) expect(Math.max(...c) - Math.min(...c)).toBeLessThan(1)
})
