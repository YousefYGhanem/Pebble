import { AbsoluteFill, Audio, Img, staticFile } from 'remotion'
import { clamp01, progress, useTime } from '../kit/time'
import { step } from '../kit/spring'
import { Island, islandAt } from '../pebble/Island'
import { Pip, type PipScript } from '../pebble/Pip'
import { Caption } from '../pebble/Caption'
import { Cursor } from '../pebble/Cursor'
import { PEEK_BOX, Peek } from '../pebble/Peek'
import { FONT, FONT_AR, FONT_TEXT, GROW, T } from '../pebble/tokens'
import { BATTERIES_GLOW, BLINKS, CAPTIONS, CLICK, CURSOR_IN, CURSOR_OUT, END, ISLAND, ISLAND_LEAVES, JELLY, MOODS, WAKE, b } from './cues'
import { PEEK, WORDS, type Lang } from './words'

// Pebble's launch film (4:5, 1080 x 1350; wide: 1920 x 1080, the Microsoft Store's trailer, without the Store badge): the island at the top of the screen changes shape through what Pebble does,
// Pip watches from below and reacts, a caption says it in one line, and the end card names it. See videos/BRAND.md.

const ease = (x: number) => 1 - Math.pow(1 - clamp01(x), 3)
/** Where things sit, tall and wide. The film is drawn round x = 540; wide, that column moves to the middle. */
const TALL = { shift: 0, caption: 1010, floor: 990, pip: 176, endPip: 440, name: 610, line: 830 }
const WIDE = { shift: 420, caption: 926, floor: 912, pip: 138, endPip: 390, name: 555, line: 775 }
const W = 1080
/** Film px per app px, by state: small states read big, full pages fit the frame (captures are 3x: crisp up to 3). */
const ZOOM: Record<string, number> = { resting: 2.6, working: 2.6, done: 2.6, music: 2.6, question: 2.2, peek: 2.4, 'page-music': 1.52, 'page-home': 1.52, 'page-pip': 1.52 }
const ZOOM_WIDE: Record<string, number> = { resting: 3, working: 3, done: 3, music: 3, question: 2.7, peek: 2.8, 'page-music': 2, 'page-home': 1.75, 'page-pip': 1.8 }

/** The battery chips on the Home capture (measured, app px): [x, y, width]. */
const BATTERIES: Record<Lang, readonly (readonly [number, number, number])[]> = {
  en: [[361.5, 230.5, 217.5], [90, 264.5, 216.5], [313, 264.5, 172]],
  ar: [[277, 230.5, 217.5], [517.5, 264.5, 216.5], [339, 264.5, 172]],
}

export type LaunchProps = { lang: Lang; fps: number; wide?: boolean; debug?: boolean }

const SCRIPT: PipScript = {
  moods: MOODS,
  wake: WAKE,
  blinks: BLINKS,
  jelly: JELLY,
  wink: END.wink,
  look: t => (t < END.pip ? { x: 0, y: -0.8 } : { x: 0, y: 0 }), // up at the island, then at you
}

export function Launch({ lang, wide = false }: LaunchProps) {
  const L = wide ? WIDE : TALL, zoom = wide ? ZOOM_WIDE : ZOOM
  const t = useTime()
  const rtl = lang === 'ar'
  const words = WORDS[lang]

  // the island now (its size springs with its zoom), so Pip can float under it
  const island = islandAt(t, ISLAND, zoom, { peek: PEEK_BOX })
  const leave = ease(progress(t, ISLAND_LEAVES, 0.7))
  const toEnd = step(t - END.pip, GROW)

  // Pip: between the island and the caption, then the centre of the end card, bigger
  const pipY = (island.h + L.floor) / 2 * (1 - toEnd) + L.endPip * toEnd
  const pipSize = L.pip + (214 - L.pip) * toEnd
  // he breathes: a slow bob over each bar (calm while asleep)
  const bob = Math.sin((t / 2) * Math.PI * 2) * (t < 0.75 ? 2 : 6)

  // the lamp over the top of the screen breathes a little on each beat
  const beat = t / 0.5, pulse = Math.exp(-(beat - Math.floor(beat)) * 5)
  const glow = 0.26 + 0.05 * pulse + 0.12 * toEnd

  const press = Math.max(0, 1 - Math.abs(t - CLICK) / 0.18)
  const pressed = clamp01((t - CLICK) / 0.06)
  const rowGlow = ease(progress(t, BATTERIES_GLOW, 0.4)) * (1 - progress(t, b(8, 2), 0.2))

  return (
    <AbsoluteFill style={{ background: T.night, overflow: 'hidden' }}>
      {/* the night: a lamp at the top (the site's hero), a faint cyan glow below */}
      <AbsoluteFill style={{ background: `radial-gradient(70% 42% at 50% 0%, rgba(124, 92, 255, ${glow}), transparent 70%)` }} />
      <AbsoluteFill style={{ background: 'radial-gradient(60% 30% at 50% 100%, rgba(83, 228, 255, 0.07), transparent 70%)' }} />

      <div style={{ position: 'absolute', left: L.shift, top: 0, width: W, height: '100%' }}>
      <Island
        t={t}
        keys={ISLAND}
        zoom={zoom}
        folder={rtl ? 'ui-ar' : 'ui'}
        top={leave * 260}
        custom={{ peek: { ...PEEK_BOX, render: z => <Peek title={PEEK[lang].title} sub={PEEK[lang].sub} level={90} rtl={rtl} scale={z / 2} /> } }}
        overlay={{
          // "Stripe", pressed: the island's likely button (accent) as you click it (measured: 298.5, 88, 74.5 x 33.5)
          question: z => (
            <div style={{
              position: 'absolute', left: 298.5 * z, top: 88 * z, width: 74.5 * z, height: 33.5 * z, borderRadius: 999,
              background: T.accent, opacity: pressed, scale: `${1 - press * 0.05}`,
              display: 'grid', placeItems: 'center', color: '#fff', fontFamily: FONT_TEXT, fontSize: 13 * z, fontWeight: 600,
            }}>Stripe</div>
          ),
          // Home: the battery chips light up
          'page-home': z => BATTERIES[lang].map(([x, y, w]) => (
            <div key={x} style={{
              position: 'absolute', left: x * z, top: y * z, width: w * z, height: 27.5 * z, borderRadius: 14 * z,
              boxShadow: `0 0 0 ${2 * rowGlow}px ${T.lavender}, 0 0 ${28 * rowGlow}px rgba(185, 168, 255, ${0.45 * rowGlow})`,
            }} />
          )),
        }}
      />

      {/* his shadow on the night: smaller when he rises */}
      <div style={{
        position: 'absolute', left: W / 2 - pipSize * 0.55, top: pipY + pipSize * 0.72, width: pipSize * 1.1, height: pipSize * 0.16, borderRadius: '50%',
        background: 'radial-gradient(closest-side, rgba(124, 92, 255, 0.32), transparent)', scale: `${1 - bob * 0.012}`,
      }} />
      <Pip t={t} script={SCRIPT} size={pipSize} x={W / 2} y={pipY + bob} />

      <Cursor t={t} from={CURSOR_IN} to={b(4, 3)} arrive={CLICK - 0.02} click={CLICK} leave={CURSOR_OUT}
        start={{ x: 760, y: wide ? 760 : 900 }} end={{ x: 540 + (336 - 412) * zoom.question - 4, y: 105 * zoom.question - 4 }} />
      </div>

      {CAPTIONS.map(([from, to, key]) => (
        <Caption key={key} t={t} from={from} to={to} text={words[key]} rtl={rtl} y={L.caption} size={72} />
      ))}

      <EndCard t={t} lang={lang} wide={wide} />
      {/* the music, composed for this grid (scripts/compose.py) */}
      <Audio src={staticFile('audio/launch.wav')} />
    </AbsoluteFill>
  )
}

function EndCard({ t, lang, wide }: { t: number; lang: Lang; wide: boolean }) {
  if (t < END.name - 0.1) return null
  const rtl = lang === 'ar', L = wide ? WIDE : TALL
  const rise = (at: number) => { const k = ease(progress(t, at, 0.55)); return { opacity: k, translate: `0 ${(1 - k) * 30}px`, filter: k < 1 ? `blur(${(1 - k) * 10}px)` : undefined } }
  return (
    <AbsoluteFill dir={rtl ? 'rtl' : 'ltr'} style={{ alignItems: 'center' }}>
      <div style={{ position: 'absolute', top: L.name, fontFamily: FONT, fontWeight: 700, fontSize: 168, letterSpacing: -5, color: T.text, ...rise(END.name) }}>Pebble</div>
      <div style={{ position: 'absolute', top: L.line, fontFamily: rtl ? FONT_AR : FONT_TEXT, fontSize: 38, color: T.muted, ...rise(END.line) }}>{WORDS[lang].line}</div>
      {!wide && <>
      <div style={{ position: 'absolute', top: 925, ...rise(END.badge) }}>
        <Img src={staticFile(`brand/ms-store-${rtl ? 'ar' : 'en'}.svg`)} style={{ display: 'block', height: 112 }} />
      </div>
      <div style={{ position: 'absolute', top: 1070, fontFamily: rtl ? FONT_AR : FONT_TEXT, fontSize: 32, color: T.muted, ...rise(END.badge + 0.15) }}>{WORDS[lang].search}</div>
      </>}
    </AbsoluteFill>
  )
}
