import fs from 'node:fs'

const wait = (ms: number) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms)

/** Puts `tmp` in place of `file`. Windows refuses while an antivirus or indexer has it open for a moment: tried again for 150 ms. */
export function replaceFile(tmp: string, file: string, rename = fs.renameSync) {
  for (let ms = 10; ; ms *= 2) {
    try { return rename(tmp, file) } catch (err) {
      if (ms > 80 || !['EPERM', 'EACCES', 'EBUSY'].includes((err as NodeJS.ErrnoException).code ?? '')) throw err
    }
    wait(ms)
  }
}
