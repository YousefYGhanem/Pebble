import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { QUIET_MS, voiceSend } from '../app/renderer/island/voice'

beforeEach(() => { vi.useFakeTimers() })
afterEach(() => { vi.useRealTimers() })
const key = (key: string, o = {}) => ({ key, keyCode: 65, ctrlKey: false, metaKey: false, altKey: false, ...o })

test('what you say is sent once, when the words stop coming', () => {
  const send = vi.fn(() => true), v = voiceSend(send)
  v.heard(false); vi.advanceTimersByTime(QUIET_MS * 2)
  expect(send).not.toHaveBeenCalled() // typed text, no voice typing
  v.start(); vi.advanceTimersByTime(60_000)
  expect(send).not.toHaveBeenCalled() // nothing said yet
  for (let i = 0; i < 5; i++) { v.heard(false); vi.advanceTimersByTime(QUIET_MS - 100) }
  v.heard(true); vi.advanceTimersByTime(QUIET_MS * 2)
  expect(send).not.toHaveBeenCalled() // still talking; then words Windows may still change
  v.heard(false); vi.advanceTimersByTime(QUIET_MS)
  expect(send).toHaveBeenCalledTimes(1)
  v.heard(false); vi.advanceTimersByTime(QUIET_MS * 2)
  expect(send).toHaveBeenCalledTimes(1) // what the microphone hears next is not sent
})

test('your own keys take over; Win+H and text put in by Windows do not', () => {
  const send = vi.fn(() => true), v = voiceSend(send)
  v.start(); v.heard(false); v.key(key('Backspace')); vi.advanceTimersByTime(QUIET_MS * 2)
  expect(send).not.toHaveBeenCalled()
  v.start(); v.heard(false); v.key(key('h', { metaKey: true })); v.key(key('Process', { keyCode: 229 })); v.key(key('a', { keyCode: 231 })); vi.advanceTimersByTime(QUIET_MS)
  expect(send).toHaveBeenCalledTimes(1)
})

test('while Pip still answers, it waits and sends after', () => {
  let busy = true
  const send = vi.fn(() => !busy), v = voiceSend(send)
  v.start(); v.heard(false); vi.advanceTimersByTime(QUIET_MS)
  busy = false; vi.advanceTimersByTime(QUIET_MS * 3)
  expect(send).toHaveBeenCalledTimes(2)
})
