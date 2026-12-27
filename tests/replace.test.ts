import { test, expect } from 'vitest'
import { replaceFile } from '../app/main/replace'

const failing = (times: number, code: string) => {
  const rename = () => { rename.calls++; if (rename.calls <= times) throw Object.assign(new Error(code), { code }) }
  rename.calls = 0
  return rename
}

test('a file that is held for a moment is replaced after all; other failures are told at once', () => {
  const held = failing(2, 'EPERM')
  replaceFile('a', 'b', held)
  expect(held.calls).toBe(3)
  const always = failing(99, 'EBUSY')
  expect(() => replaceFile('a', 'b', always)).toThrow('EBUSY')
  expect(always.calls).toBe(5)
  const gone = failing(99, 'ENOENT')
  expect(() => replaceFile('a', 'b', gone)).toThrow('ENOENT')
  expect(gone.calls).toBe(1)
})
