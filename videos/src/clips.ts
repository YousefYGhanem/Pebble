// The four Reddit clips as data. Times are seconds into the clip. Footage was recorded with
// `electron . --record=videos/public/footage/<dir> --capture-scale=2` (30 fps, 1648x960, the real island).

export type Caption = { from: number; to: number; text: string; accent?: string }
export type TermLine = { at: number; text: string; kind: 'you' | 'step' | 'warn' | 'ok' }
export type CamKey = { t: number; zoom: number; x: number; y: number } // (x, y): the point that stays centred, in screen px
export type CursorKey = { t: number; x: number; y: number; click?: boolean }

export type ClipSpec = {
  id: string
  footage: string
  frames: number
  /** the footage ends here; the end card follows */
  footageEnd: number
  captions: Caption[]
  terminal?: { title: string; lines: TermLine[] }
  camera: CamKey[]
  cursor?: CursorKey[]
  end: { line: string; accent: string }
}

// where the island's Allow button lands on screen (footage px 606,191 at scale ISLAND_SCALE, measured on frame 200)
export const ISLAND_SCALE = 0.75
export const ISLAND_TOP = 18
const allowX = (1920 - 1648 * ISLAND_SCALE) / 2 + 606 * ISLAND_SCALE
const allowY = ISLAND_TOP + 191 * ISLAND_SCALE
const islandX = 960, islandY = ISLAND_TOP + 60

// zoom on the small pill: it sits mid-frame, about twice its size
const pill = (t: number): CamKey => ({ t, zoom: 1.9, x: islandX, y: 150 })
const wide = (t: number): CamKey => ({ t, zoom: 1, x: 960, y: 540 })

// an agent's turn: working (1.5 s), asks (5 s), done after the click (9 s), Pip happy (10.5 s)
const agentClip = (id: string, footage: string, agent: string): ClipSpec => ({
  id, footage, frames: 397, footageEnd: 13,
  captions: [
    { from: 0.4, to: 4.7, text: `${agent} is working`, accent: 'working' },
    { from: 5.3, to: 8.7, text: 'Needs you? Answer from the island', accent: 'from the island' },
    { from: 9.3, to: 12.8, text: 'Done. No hunting for the terminal', accent: 'Done.' }
  ],
  terminal: {
    title: `${agent} · webshop`,
    lines: [
      { at: 0.3, kind: 'you', text: 'fix the cart total when a coupon is used' },
      { at: 1.6, kind: 'step', text: 'Read cart.js' },
      { at: 1.9, kind: 'step', text: 'Grep "total"' },
      { at: 2.2, kind: 'step', text: 'Edit cart.js' },
      { at: 5.0, kind: 'warn', text: 'Waiting for permission: Bash(npm install stripe)' },
      { at: 9.1, kind: 'ok', text: 'Bash(npm install stripe)' },
      { at: 9.6, kind: 'ok', text: 'The total now applies the coupon after quantities.' }
    ]
  },
  camera: [
    { t: 0, zoom: 1, x: 960, y: 540 },
    { t: 5.2, zoom: 1, x: 960, y: 540 },
    { t: 6.2, zoom: 1.45, x: islandX, y: 300 },
    { t: 9.2, zoom: 1.45, x: islandX, y: 300 },
    { t: 10.2, zoom: 1, x: 960, y: 540 }
  ],
  cursor: [
    { t: 0, x: 1500, y: 900 },
    { t: 5.6, x: 1500, y: 900 },
    { t: 7.4, x: allowX, y: allowY },
    { t: 8.6, x: allowX, y: allowY, click: true },
    { t: 10.4, x: 1380, y: 820 }
  ],
  end: { line: 'Your AI agents, at the top of your screen', accent: 'AI agents' }
})

export const CLIPS: ClipSpec[] = [
  agentClip('claude', 'claude', 'Claude Code'),
  agentClip('codex', 'codex', 'Codex'),
  {
    // resting 0, music 1.2, Music page 5.2, Notes 8.2, focus 10.7, Widgets 13.2
    id: 'windows', footage: 'windows', frames: 492, footageEnd: 16.2,
    captions: [
      { from: 1.4, to: 5.0, text: 'The song you play, in a living island', accent: 'living island' },
      { from: 5.4, to: 8.0, text: 'Hover for the player and synced lyrics', accent: 'synced lyrics' },
      { from: 8.4, to: 10.5, text: 'Notes, one hover away', accent: 'Notes' },
      { from: 10.9, to: 13.0, text: 'A focus timer', accent: 'focus' },
      { from: 13.4, to: 16.0, text: 'And widgets for your day', accent: 'widgets' }
    ],
    camera: [wide(0), wide(0.9), pill(1.7), pill(4.6), wide(5.3)],
    cursor: [
      { t: 0, x: 1400, y: 760 },
      { t: 4.4, x: 1400, y: 760 },
      { t: 5.1, x: islandX + 120, y: islandY },
      { t: 15.8, x: islandX + 160, y: islandY + 10 }
    ],
    end: { line: 'A living island for Windows', accent: 'living island' }
  },
  {
    // resting 0, music 1, working 3.5, ask 6, done 8.5, Files 10.5, Clipboard 12.5, Pip's chat 14.5
    id: 'overview', footage: 'overview', frames: 516, footageEnd: 17,
    captions: [
      { from: 1.2, to: 3.3, text: 'Music and lyrics', accent: 'lyrics' },
      { from: 3.7, to: 5.8, text: 'Your AI agents, live', accent: 'live' },
      { from: 6.2, to: 8.3, text: 'Answer them from the island', accent: 'from the island' },
      { from: 8.7, to: 10.3, text: 'Done, with Pip cheering', accent: 'Pip' },
      { from: 10.7, to: 14.3, text: 'Files and clipboard history', accent: 'Files' },
      { from: 14.7, to: 16.8, text: 'And a chat with Pip', accent: 'Pip' }
    ],
    camera: [wide(0), wide(0.7), pill(1.4), pill(5.6), { t: 6.4, zoom: 1.35, x: islandX, y: 280 }, { t: 8.2, zoom: 1.35, x: islandX, y: 280 }, pill(8.9), pill(10.1), wide(10.7)],
    end: { line: 'Free and open source, for Windows 10 and 11', accent: 'open source' }
  }
]
