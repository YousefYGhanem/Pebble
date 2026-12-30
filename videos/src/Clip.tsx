import React from 'react'
import { AbsoluteFill, Easing, Img, interpolate, staticFile, useCurrentFrame, useVideoConfig } from 'remotion'
import { CLIPS, ISLAND_SCALE, ISLAND_TOP, type CamKey, type Caption, type ClipSpec, type CursorKey, type TermLine } from './clips'

// Colours and type from the site (site/src/global.css), as hex so they can animate.
const C = { bg: '#08070d', text: '#f4f4f6', muted: '#9b99ab', lavender: '#b9a8ff', accent: '#7c5cff', cyan: '#53e4ff' }
const DISPLAY = "'Segoe UI Variable Display', 'Segoe UI Variable', 'Segoe UI', system-ui, sans-serif"
const MONO = "ui-monospace, 'Cascadia Code', Consolas, monospace"
const easeOut = Easing.bezier(0.22, 1, 0.36, 1)
const END_CARD = 3.2

export const clipDuration = (c: ClipSpec) => c.footageEnd + END_CARD

const clamp01 = (v: number) => Math.min(1, Math.max(0, v))
const ramp = (t: number, from: number, dur: number) => easeOut(clamp01((t - from) / dur))

// a value between timed keys, eased from one key to the next
function between<K extends { t: number }>(t: number, keys: K[], pick: (k: K) => number[]): number[] {
  if (t <= keys[0]!.t) return pick(keys[0]!)
  for (let i = 1; i < keys.length; i++) {
    const a = keys[i - 1]!, b = keys[i]!
    if (t <= b.t) {
      const p = easeOut(clamp01((t - a.t) / (b.t - a.t)))
      return pick(a).map((v, j) => v + (pick(b)[j]! - v) * p)
    }
  }
  return pick(keys[keys.length - 1]!)
}

function camera(t: number, keys: CamKey[]) {
  const [zoom, x, y] = between(t, keys, k => [Math.log(k.zoom), k.x, k.y])
  const z = Math.exp(zoom!)
  // keep (x, y) at the centre of the frame
  return { transform: `translate(${960 - x! * z}px, ${540 - y! * z}px) scale(${z})`, transformOrigin: '0 0' }
}

const Wallpaper: React.FC = () => (
  <AbsoluteFill style={{ background: C.bg }}>
    <AbsoluteFill style={{
      background: `radial-gradient(40% 50% at 25% 35%, ${C.accent}66, transparent 70%),
        radial-gradient(35% 45% at 80% 75%, ${C.cyan}33, transparent 70%),
        radial-gradient(50% 60% at 60% 5%, ${C.lavender}2e, transparent 70%)`
    }} />
  </AbsoluteFill>
)

const Island: React.FC<{ clip: ClipSpec; t: number }> = ({ clip, t }) => {
  const i = Math.min(clip.frames - 1, Math.max(0, Math.floor(t * 30)))
  return (
    <Img
      src={staticFile(`footage/${clip.footage}/frames/${String(i).padStart(5, '0')}.png`)}
      style={{ position: 'absolute', left: (1920 - 1648 * ISLAND_SCALE) / 2, top: ISLAND_TOP, width: 1648 * ISLAND_SCALE }}
    />
  )
}

// the site's hero terminal (Hero.svelte .term), lines appear as the agent works
const LINE: Record<TermLine['kind'], { color: string; mark: string }> = {
  you: { color: '#ffffff', mark: '›' }, step: { color: '#9fb4ff', mark: '●' }, warn: { color: '#fbbf24', mark: '?' }, ok: { color: '#4ade80', mark: '✓' }
}
const Terminal: React.FC<{ title: string; lines: TermLine[]; t: number }> = ({ title, lines, t }) => (
  <div style={{
    position: 'absolute', left: 960 - 520, top: 560, width: 1040, borderRadius: 22, overflow: 'hidden',
    background: 'rgba(14,13,21,0.82)', border: '1px solid rgba(255,255,255,0.09)', boxShadow: '0 40px 80px -24px rgba(0,0,0,0.85)',
    opacity: ramp(t, 0, 0.5), translate: `0 ${(1 - ramp(t, 0, 0.6)) * 24}px`
  }}>
    <div style={{ display: 'flex', alignItems: 'center', gap: 10, padding: '14px 20px', borderBottom: '1px solid rgba(255,255,255,0.06)', color: C.muted, fontFamily: DISPLAY, fontSize: 22 }}>
      {[0, 1, 2].map(i => <i key={i} style={{ width: 14, height: 14, borderRadius: 7, background: 'rgba(255,255,255,0.14)' }} />)}
      <span style={{ marginLeft: 10 }}>{title}</span>
    </div>
    <div style={{ padding: '18px 26px 24px', fontFamily: MONO, fontSize: 26, lineHeight: 1.7, minHeight: 7 * 26 * 1.7 }}>
      {lines.filter(l => t >= l.at).map(l => (
        <div key={l.text} style={{ color: LINE[l.kind].color, whiteSpace: 'nowrap', opacity: ramp(t, l.at, 0.35), translate: `${(1 - ramp(t, l.at, 0.45)) * -14}px 0` }}>
          {LINE[l.kind].mark} {l.text}
        </div>
      ))}
      <span style={{ display: 'inline-block', width: 14, height: 28, verticalAlign: -4, background: 'rgba(255,255,255,0.7)', opacity: Math.floor(t / 0.55) % 2 ? 0 : 1 }} />
    </div>
  </div>
)

// one line in the site's h2 style, the accent words in the hero's gradient; it rises in blurred and fades out
const Words: React.FC<{ text: string; accent?: string; p: number; size: number }> = ({ text, accent, p, size }) => {
  const at = accent ? text.indexOf(accent) : -1
  const parts = at < 0 ? [text] : [text.slice(0, at), accent!, text.slice(at + accent!.length)]
  return (
    <div style={{
      fontFamily: DISPLAY, fontWeight: 650, fontSize: size, letterSpacing: '-0.035em', color: C.text, textAlign: 'center', lineHeight: 1.1,
      opacity: p, translate: `0 ${(1 - p) * 0.4 * size}px`, filter: `blur(${(1 - p) * 8}px)`, textShadow: '0 4px 30px rgba(0,0,0,0.6)'
    }}>
      {parts.map((s, i) => i === 1
        ? <span key={i} style={{ background: `linear-gradient(90deg, ${C.lavender}, #8b6dff 45%, ${C.cyan})`, WebkitBackgroundClip: 'text', backgroundClip: 'text', color: 'transparent' }}>{s}</span>
        : <span key={i}>{s}</span>)}
    </div>
  )
}

const Captions: React.FC<{ caps: Caption[]; t: number; top: number }> = ({ caps, t, top }) => {
  const c = caps.find(c => t >= c.from && t < c.to)
  if (!c) return null
  const p = Math.min(ramp(t, c.from, 0.5), 1 - ramp(t, c.to - 0.35, 0.35))
  return <div style={{ position: 'absolute', left: 0, right: 0, top }}><Words text={c.text} accent={c.accent} p={p} size={64} /></div>
}

// the Windows arrow; it squashes a little on a click
const Cursor: React.FC<{ keys: CursorKey[]; t: number }> = ({ keys, t }) => {
  const [x, y] = between(t, keys, k => [k.x, k.y])
  const click = keys.find(k => k.click && t >= k.t && t < k.t + 0.25)
  const s = click ? 1 - 0.18 * Math.sin(((t - click.t) / 0.25) * Math.PI) : 1
  return (
    <svg width={34} height={48} viewBox="0 0 17 24" style={{ position: 'absolute', left: x, top: y, scale: String(s), transformOrigin: '0 0', filter: 'drop-shadow(0 2px 3px rgba(0,0,0,0.5))' }}>
      <path d="M1 1 L1 19 L5.5 14.8 L8.6 22 L11.6 20.7 L8.6 13.7 L14.6 13.7 Z" fill="#fff" stroke="#000" strokeWidth={1.1} strokeLinejoin="round" />
    </svg>
  )
}

const EndCard: React.FC<{ clip: ClipSpec; t: number }> = ({ clip, t }) => {
  const p = ramp(t, 0, 0.7)
  return (
    <AbsoluteFill style={{ opacity: p, alignItems: 'center', justifyContent: 'center', gap: 34 }}>
      <Wallpaper />
      <Img src={staticFile('logo.svg')} style={{ width: 150, opacity: p, scale: String(0.85 + 0.15 * ramp(t, 0.05, 0.8)) }} />
      <div style={{ position: 'relative', fontFamily: DISPLAY, fontWeight: 650, fontSize: 92, letterSpacing: '-0.04em', color: C.text, opacity: ramp(t, 0.15, 0.6) }}>Pebble</div>
      <Words text={clip.end.line} accent={clip.end.accent} p={ramp(t, 0.35, 0.7)} size={52} />
      <div style={{ position: 'relative', fontFamily: DISPLAY, fontSize: 30, color: C.muted, opacity: ramp(t, 0.7, 0.6) }}>
        Free · open source (MIT) · yousefyghanem.github.io/Pebble
      </div>
    </AbsoluteFill>
  )
}

export const Clip: React.FC<{ id: string }> = ({ id }) => {
  const clip = CLIPS.find(c => c.id === id)!
  const frame = useCurrentFrame(), { fps } = useVideoConfig()
  const t = frame / fps
  const ft = Math.min(t, clip.footageEnd)
  return (
    <AbsoluteFill style={{ background: C.bg, overflow: 'hidden' }}>
      <Wallpaper />
      <AbsoluteFill style={camera(ft, clip.camera)}>
        {clip.terminal && <Terminal title={clip.terminal.title} lines={clip.terminal.lines} t={ft} />}
        <Island clip={clip} t={ft} />
        {clip.cursor && t < clip.footageEnd + 0.4 && <Cursor keys={clip.cursor} t={ft} />}
      </AbsoluteFill>
      {t < clip.footageEnd && <Captions caps={clip.captions} t={t} top={clip.terminal ? 450 : 880} />}
      {t >= clip.footageEnd - 0.2 && <EndCard clip={clip} t={t - clip.footageEnd + 0.2} />}
      {/* a soft fade in from black */}
      <AbsoluteFill style={{ background: C.bg, opacity: 1 - interpolate(frame, [0, 10], [0, 1], { extrapolateRight: 'clamp' }), pointerEvents: 'none' }} />
    </AbsoluteFill>
  )
}
