import { cubicOut } from 'svelte/easing'
import type { TransitionConfig } from 'svelte/transition'

// Svelte transitions in the one motion scale of tokens.css, for things that come and go. With less motion they are at once.
const still = (node: Element) => !!node.closest('.reduced') || matchMedia('(prefers-reduced-motion: reduce)').matches

/** one thing takes another's place (an icon, a digit): both share a cell; from = how far it comes from, in em */
export function swap(node: Element, o: { from?: number; scale?: number } = {}): TransitionConfig {
  const { from = 0, scale = 1 } = o
  return {
    duration: still(node) ? 0 : 250, easing: cubicOut,
    css: (t, u) => `opacity:${t};filter:blur(${u * 2}px);transform:translateY(${from * u}em) scale(${1 - (1 - scale) * u})`
  }
}

/** a list's row: it fades first, then its place closes; a new one opens the same way. A row with a tick shows it first */
export function fold(node: HTMLElement, _: unknown, { direction }: { direction: 'in' | 'out' | 'both' }): TransitionConfig {
  const h = node.offsetHeight
  if (direction === 'out') node.classList.add('gone') // here, as Svelte tells of an outro only after its delay
  return {
    delay: node.querySelector('.finished, [aria-busy=true]') && !still(node) ? 550 : 0,
    duration: still(node) ? 0 : 320, easing: cubicOut,
    css: t => `height:${h * Math.min(1, t / 0.6)}px;min-height:0;padding-block:0;overflow:hidden;opacity:${Math.max(0, (t - 0.6) / 0.4)}`
  }
}
