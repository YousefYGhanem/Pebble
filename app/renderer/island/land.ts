import { markdown } from './md'

/**
 * An answer that streams in: each new word lands softly. The text is drawn again with every piece that arrives, so a
 * word remembers when it first came and carries on from there instead of starting over.
 */
export function land(node: HTMLElement, o: { text: string; live: boolean }) {
  const born: number[] = []
  let shown: string | undefined
  function draw({ text, live }: typeof o) {
    if (text === shown && !(live && !born.length)) return // the state came again, not new words
    shown = text
    node.innerHTML = markdown(text) // escaped there
    if (!live && !born.length) return // an old message: just there
    const now = performance.now(), walk = document.createTreeWalker(node, NodeFilter.SHOW_TEXT)
    const texts: Text[] = []
    while (walk.nextNode()) if (!walk.currentNode.parentElement?.closest('pre')) texts.push(walk.currentNode as Text)
    let i = 0, fresh = 0
    for (const n of texts) {
      const parts = document.createDocumentFragment()
      for (const p of n.data.split(/(\s+)/)) {
        if (!p.trim()) { parts.append(p); continue }
        const at = (born[i] ??= now + Math.min(fresh++, 20) * 24)
        i++
        if (now - at > 450) { parts.append(p); continue }
        const s = document.createElement('span')
        s.className = 'landing'
        s.style.animationDelay = `${Math.round(at - now)}ms`
        s.textContent = p
        parts.append(s)
      }
      n.replaceWith(parts)
    }
  }
  draw(o)
  return { update: draw }
}
