/**
 * The highlight under the chosen button of a row (`.on`): it slides to the next one instead of jumping. use:pill on the
 * row; tokens.css draws it. The first time, and after a change of size, it is just there.
 */
export function pill(row: HTMLElement) {
  const mark = document.createElement('span')
  mark.className = 'pill'
  mark.setAttribute('aria-hidden', 'true')
  row.prepend(mark)
  let at: HTMLElement | null = null
  function place() {
    const on = row.querySelector<HTMLElement>(':scope > .on')
    mark.hidden = !on
    if (!on) { at = null; return }
    mark.classList.toggle('moves', !!at && at !== on)
    at = on
    mark.style.cssText = `width:${on.offsetWidth}px;height:${on.offsetHeight}px;transform:translate(${on.offsetLeft}px,${on.offsetTop}px)`
  }
  place()
  const chosen = new MutationObserver(m => { if (m.some(x => x.target !== mark)) place() })
  chosen.observe(row, { subtree: true, childList: true, attributes: true, attributeFilter: ['class'] })
  // the font, the language or the row's width changed
  const size = new ResizeObserver(place)
  size.observe(row)
  return { destroy() { chosen.disconnect(); size.disconnect(); mark.remove() } }
}
