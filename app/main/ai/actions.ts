import { z } from 'zod'
import type { Did } from '../../shared/chat'
import type { Widget } from '../../shared/connectors'
import { focusLeft, type Action, type ExtrasState } from '../../shared/extras'
import type { Session } from '../../shared/state'
import { MAX_NOTES, MAX_TIMERS, MAX_TODOS, validAction } from '../extras'
import { randomUUID } from 'node:crypto'

// What Pip can do when you ask him in the chat. Each tool builds one of the island's own actions (shared/extras.ts).
// Never here: agents' permissions, the clipboard, note texts, files, screen time, commands, settings. A window you
// show Pip can carry text that tries to give orders; the worst it may reach is this list.

export interface Deps {
  state(): ExtrasState
  act(a: Action): Promise<unknown>
  sessions(): Session[]
  widgets(): Widget[]
}

/** said: what the AI is told. label: what the chat shows (none: only looked). undo: false when there is nothing left to undo. */
export interface Done { said: string; label?: Did['label']; undo?(): Promise<boolean> }
export interface Tool {
  name: string
  description: string
  schema: Record<string, unknown>
  /** Checks the input and what is there now; throws (in words for the AI) when it cannot be done. ask: you say yes first. */
  prepare(input: unknown): { ask?: Did['label']; run(): Promise<Done> }
}

const two = (n: number) => String(n).padStart(2, '0')
/** 2026-12-22T18:00, on this PC's clock: how the AI reads and writes times */
export function localTime(t: number): string {
  const d = new Date(t)
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}T${two(d.getHours())}:${two(d.getMinutes())}`
}
/** The other way; throws for a day that does not exist and for the past. */
export function futureTime(s: string, now = Date.now()): number {
  const t = /^\d{4}-\d\d-\d\dT\d\d:\d\d(:\d\d)?$/.test(s) ? new Date(s).getTime() : NaN
  if (Number.isNaN(t) || localTime(t).slice(0, 10) !== s.slice(0, 10)) throw new Error(`"${s}" is not a local time like ${localTime(now)}`)
  if (t <= now) throw new Error(`${s} has passed: it is ${localTime(now)} now`)
  return t
}

export function pipTools(d: Deps): Tool[] {
  const act = async (a: Action) => {
    if (!validAction(a)) throw new Error('that is not possible with these values')
    return d.act(a)
  }
  const tool = <S extends z.ZodType>(name: string, description: string, input: S, prepare: (i: z.infer<S>) => ReturnType<Tool['prepare']>): Tool => ({
    name, description, schema: z.toJSONSchema(input),
    prepare: raw => {
      const r = input.safeParse(raw)
      if (!r.success) throw new Error(z.prettifyError(r.error))
      return prepare(r.data)
    }
  })
  const openTask = (id: string) => {
    const t = d.state().todos.find(x => x.id === id && !x.done)
    if (!t) throw new Error('there is no open task with that id: get_status lists them')
    return t
  }
  const timer = (id: string) => {
    const t = d.state().timers.find(x => x.id === id)
    if (!t) throw new Error('there is no timer with that id: get_status lists them')
    return t
  }

  return [
    tool('get_status', "Reads what is in Pebble now: tasks, timers, the focus round, the song, the volume, the calendar's next events and the coding agents. Use it for questions about these, and to find the id of a task or timer.", z.object({}), () => ({
      run: async () => {
        const s = d.state(), now = Date.now()
        return { said: JSON.stringify({
          tasks: s.todos.map(t => ({ id: t.id, text: t.text, done: t.done, due: t.due && localTime(t.due), daily: t.daily })),
          timers: s.timers.map(t => ({ id: t.id, name: t.name, secondsLeft: Math.max(0, Math.round((t.endsAt - now) / 1000)) })),
          focus: s.focus && { secondsLeft: focusLeft(s.focus, now), paused: s.focus.left !== undefined, break: !!s.focus.break },
          song: s.media && { title: s.media.title, artist: s.media.artist, playing: s.media.playing },
          volume: s.volume,
          calendar: d.widgets().filter(w => w.plugin === 'calendar').map(w => ({ text: w.text, lines: w.lines, events: w.events?.map(e => ({ title: e.title, at: localTime(e.at) })) })),
          agents: d.sessions().map(x => ({ agent: x.agent, project: x.project, state: x.status }))
        }) }
      }
    })),
    tool('start_timer', 'Starts a countdown. For a time of day use add_task.', z.object({ seconds: z.number().int().min(1).max(7 * 86400), name: z.string().max(60).optional().describe('what it is for, in the words of the user') }), i => ({
      run: async () => {
        if (d.state().timers.length >= MAX_TIMERS) throw new Error(`${MAX_TIMERS} timers are running already, the most Pebble keeps`)
        const before = new Set(d.state().timers.map(t => t.id)), name = i.name?.trim() ?? ''
        await act({ do: 'timer.start', seconds: i.seconds, name })
        const id = d.state().timers.find(t => !before.has(t.id))?.id
        if (!id) throw new Error('the timer did not start')
        return { said: `Started timer ${name && `"${name}" `}for ${i.seconds} seconds (id ${id})`, label: { key: name ? 'timerNamed' : 'timer', name, seconds: i.seconds },
          undo: async () => { if (!d.state().timers.some(t => t.id === id)) return false; await act({ do: 'timer.stop', id }); return true } }
      }
    })),
    tool('add_task', 'Adds a task to the list. With a time, Pebble reminds the user then.', z.object({
      text: z.string().trim().min(1).max(300), at: z.string().optional().describe('when to remind, local time, like 2026-12-22T18:00'), daily: z.boolean().optional().describe('every day at that time; needs at')
    }), i => {
      if (i.daily && !i.at) throw new Error('a daily task needs a time')
      const due = i.at ? futureTime(i.at) : undefined
      return { run: async () => {
        if (d.state().todos.length >= MAX_TODOS && !d.state().todos.some(t => t.done)) throw new Error(`the list is full (${MAX_TODOS} tasks): the user has to remove some first`)
        const before = new Set(d.state().todos.map(t => t.id))
        await act({ do: 'todo.add', text: i.text, due, daily: i.daily })
        const id = d.state().todos.find(t => !before.has(t.id))?.id
        if (!id) throw new Error('the task was not added')
        return { said: `Added task "${i.text}"${i.at ? `, ${i.daily ? 'every day from' : 'reminder at'} ${i.at}` : ''} (id ${id})`, label: { key: i.daily ? 'taskDaily' : due ? 'taskAt' : 'task', name: i.text, at: due },
          undo: async () => { if (!d.state().todos.some(t => t.id === id)) return false; await act({ do: 'todo.remove', id }); return true } }
      } }
    }),
    tool('add_note', 'Writes a new note. It never changes an old one.', z.object({ text: z.string().trim().min(1).max(20000) }), i => ({
      run: async () => {
        const notes = d.state().notes
        if (notes.length >= MAX_NOTES) throw new Error(`the notes are full (${MAX_NOTES}): the user has to remove some first`)
        const n = { id: randomUUID(), text: i.text, at: Date.now() }
        await act({ do: 'notes.save', notes: [n, ...notes] })
        return { said: 'Wrote the note', label: { key: 'note', name: i.text.split('\n')[0]!.slice(0, 60) },
          undo: async () => {
            const now = d.state().notes
            if (!now.some(x => x.id === n.id && x.text === n.text)) return false // gone, or you wrote more in it
            await act({ do: 'notes.save', notes: now.filter(x => x.id !== n.id) })
            return true
          } }
      }
    })),
    tool('control_music', 'Controls the song that plays on this PC.', z.object({ action: z.enum(['pause', 'play', 'next', 'previous']) }), i => ({
      run: async () => {
        const m = d.state().media
        if (!m) throw new Error('nothing plays on this PC')
        if (i.action === (m.playing ? 'play' : 'pause')) return { said: `It is ${m.playing ? 'playing' : 'paused'} already` }
        if (await act({ do: 'media', action: i.action === 'play' ? 'toggle' : i.action }) === false) throw new Error('the player did not take it')
        return { said: `Done: ${i.action}`, label: { key: i.action } }
      }
    })),
    tool('set_volume', 'Sets the volume of the speakers, or mutes them.', z.object({ level: z.number().min(0).max(100).optional(), muted: z.boolean().optional() }), i => {
      if (i.level === undefined && i.muted === undefined) throw new Error('give a level or muted')
      return { run: async () => {
        const v = d.state().volume
        if (!v) throw new Error('the volume cannot be read on this PC now')
        const was = { volume: v.level, muted: v.muted }
        await act({ do: 'volume', volume: i.level, muted: i.muted })
        return { said: `Volume ${i.level ?? v.level}, ${(i.muted ?? v.muted) ? 'muted' : 'not muted'}`, label: i.level !== undefined ? { key: 'volume', n: Math.round(i.level) } : { key: i.muted ? 'mute' : 'unmute' },
          undo: async () => { await act({ do: 'volume', ...was }); return true } }
      } }
    }),
    tool('focus', 'The focus round (a pomodoro). stop asks the user first.', z.object({ action: z.enum(['start', 'pause', 'resume', 'stop']), minutes: z.number().int().min(1).max(1440).optional().describe('for start; 25 if left out') }), i => {
      const check = () => {
        const f = d.state().focus
        if (i.action === 'start' ? f : !f) throw new Error(f ? 'a round is on already: stop it first' : 'no focus round is on')
        if (i.action === 'pause' && f!.left !== undefined) throw new Error('it is paused already')
        if (i.action === 'resume' && f!.left === undefined) throw new Error('it is running already')
      }
      check()
      return { ask: i.action === 'stop' ? { key: 'focusStop' } : undefined, run: async () => {
        check()
        const seconds = (i.minutes ?? 25) * 60
        await act(i.action === 'start' ? { do: 'focus.start', seconds } : { do: `focus.${i.action}` })
        return { said: `Focus: ${i.action}${i.action === 'start' ? `, ${seconds / 60} minutes` : ''}`,
          label: i.action === 'start' ? { key: 'focusStart', seconds } : { key: i.action === 'pause' ? 'focusPause' : i.action === 'resume' ? 'focusResume' : 'focusStop' } }
      } }
    }),
    tool('finish_task', 'Ticks an open task. The user confirms it first.', z.object({ id: z.string() }), i => {
      const label = { key: 'finish', name: openTask(i.id).text }
      return { ask: label, run: async () => { openTask(i.id); await act({ do: 'todo.toggle', id: i.id }); return { said: `Ticked "${label.name}"`, label } } }
    }),
    tool('stop_timer', 'Stops a running timer. The user confirms it first.', z.object({ id: z.string() }), i => {
      const label = { key: 'timerStop', name: timer(i.id).name }
      return { ask: label, run: async () => { timer(i.id); await act({ do: 'timer.stop', id: i.id }); return { said: `Stopped timer "${label.name}"`, label } } }
    })
  ]
}
