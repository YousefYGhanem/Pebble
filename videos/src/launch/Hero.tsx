import { AbsoluteFill } from 'remotion'
import type { Mood } from '../../../app/shared/pip'
import { Pip } from '../pebble/Pip'
import { T, tintOf } from '../pebble/tokens'

// The Store page's "super hero art" (1920 x 1080, a still): Pip among his moods. The Store wants no text and no app
// pictures in it, and nothing important in the bottom third (it fades it).
const PIPS: readonly (readonly [Mood, x: number, y: number, size: number, blur: number])[] = [
  ['dancing', 250, 190, 96, 5], ['sleepy', 1690, 640, 110, 6], ['focused', 440, 560, 168, 1.5], ['alert', 1470, 250, 150, 1.5],
  ['happy', 1330, 660, 120, 0], ['idle', 940, 420, 400, 0],
]

export function Hero() {
  return (
    <AbsoluteFill style={{ background: T.night, overflow: 'hidden' }}>
      <AbsoluteFill style={{ background: 'radial-gradient(60% 75% at 49% 30%, rgba(124, 92, 255, 0.42), transparent 72%)' }} />
      <AbsoluteFill style={{ background: 'radial-gradient(60% 40% at 50% 100%, rgba(83, 228, 255, 0.1), transparent 70%)' }} />
      {PIPS.map(([mood, x, y, size, blur]) => (
        <AbsoluteFill key={mood} style={{ filter: blur ? `blur(${blur}px)` : undefined }}>
          <div style={{ position: 'absolute', left: x - size * 1.3, top: y - size * 1.3, width: size * 2.6, height: size * 2.6, background: `radial-gradient(closest-side, ${tintOf(mood).color}55, transparent)` }} />
          <Pip t={1} script={{ moods: [[0, mood]], look: () => ({ x: (940 - x) / 900, y: (420 - y) / 900 }) }} size={size} x={x} y={y} canvas={size * 3} />
        </AbsoluteFill>
      ))}
    </AbsoluteFill>
  )
}
