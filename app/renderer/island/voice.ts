/** Voice typing has gone quiet this long: you are done talking. */
export const QUIET_MS = 2000

/**
 * Sends what you said once you stop talking. Windows' voice typing does not tell when that is, so it is the words that
 * stop coming. It works for one message at a time: Pip reading his answer aloud must not become your next one.
 */
export function voiceSend(send: () => boolean) {
  let on = false, timer: ReturnType<typeof setTimeout> | undefined
  const stop = () => { on = false; clearTimeout(timer) }
  const wait = () => {
    clearTimeout(timer)
    timer = setTimeout(() => { if (send()) stop(); else wait() }, QUIET_MS) // not now (Pip is still answering): a bit later
  }
  return {
    start() { stop(); on = true },
    /** the text changed; unfinished: Windows may still change these words */
    heard(unfinished: boolean) { if (!on) return; if (unfinished) clearTimeout(timer); else wait() },
    /** you type or edit by hand: you send it yourself */
    key(e: Pick<KeyboardEvent, 'key' | 'keyCode' | 'ctrlKey' | 'metaKey' | 'altKey'>) {
      // 229 and 231: text put in by Windows, not a key you pressed; Win+H itself opens voice typing
      if (e.keyCode === 229 || e.keyCode === 231 || e.metaKey || e.ctrlKey || e.altKey) return
      if (e.key.length === 1 || /^(Backspace|Delete|Enter|Arrow\w+|Home|End)$/.test(e.key)) stop()
    },
    stop
  }
}
