<script lang="ts">
  // Pip's page: one box for everything. Instant answers show above it as you type (sums, conversions, times,
  // colours, translations, timers, clipboard tools: Instant.svelte), and Enter takes them; anything else is a
  // message to Pip, whose answer streams in (who answers: Settings → Pip's chat). Tab always asks Pip.
  // While he thinks, Pip himself comes to the middle of the page (App draws him there: onstage), and his words land softly.
  // Look shows Pip a window (its picture and text go with your next message); the mic starts Windows voice typing.
  import type { Action, ExtrasState } from '../../shared/extras'
  import type { ChatState, Did } from '../../shared/chat'
  import type { Settings } from '../../shared/settings'
  import { land } from './land'
  import { voiceSend } from './voice'
  import Icon from './Icon.svelte'
  import Instant from './Instant.svelte'
  import Orb from './Orb.svelte'
  import Swap from './Swap.svelte'
  import { locale, t } from '../i18n.svelte'
  import { clock, hhmm } from './pages'

  let { chat, act, listen = false, heard = () => {}, name = 'Pip', extras, quick, reduced = false, sendVoice = false, onstage = () => {} }: {
    chat: ChatState; act: (a: Action) => void; listen?: boolean; heard?: () => void; name?: string; extras?: ExtrasState | null; quick: Settings['quick']; reduced?: boolean; /** what you say is sent when you stop talking */ sendVoice?: boolean; /** the middle of the place kept for Pip while he thinks (on screen), null when he may go back */ onstage?: (at: { x: number; y: number } | null) => void
  } = $props()
  let instant = $state<Instant>()
  const EXAMPLES = ['15% of 80', 'how much is 100 dollars in euros', 'what time is it in Tokyo', 'translate good morning to French', 'set a timer for 10 minutes', '#53e4ff']
  let text = $state('')
  let list = $state<HTMLDivElement>()
  let box = $state<HTMLTextAreaElement>()
  let speaking = $state<number | null>(null)
  let skip = $state<number[]>([]) // Word fixes you unticked

  const waiting = $derived(!!chat.messages.at(-1)?.actions?.some(d => d.state === 'waiting'))
  const thinking = $derived(chat.busy && !waiting && !(chat.messages.at(-1)?.role === 'assistant' && chat.messages.at(-1)?.text))
  let stage = $state<HTMLDivElement>()
  $effect(() => {
    if (!stage) return
    const tell = () => { const r = stage!.getBoundingClientRect(); onstage({ x: r.left + r.width / 2, y: r.top + r.height / 2 }) }
    tell()
    const timer = setTimeout(tell, 280) // the page may still be sliding in
    return () => { clearTimeout(timer); onstage(null) }
  })
  // an answer you watched arrive (an old one is just there)
  let live = $state(0)
  $effect(() => { if (chat.busy) live = chat.messages.at(-1)?.at ?? 0 })

  // keep the newest words in view while the answer grows
  $effect(() => { void chat.messages.at(-1)?.text; void chat.messages.at(-1)?.actions; list?.scrollTo({ top: list.scrollHeight }) })
  // the voice shortcut: type here by voice (once: opening the page later doesn't start it again)
  $effect(() => { if (listen && box) { heard(); dictate() } })

  // the page opened (also by its shortcut): ready to type
  $effect(() => { box?.focus() })

  function send(words = text) {
    text = words
    if (!text.trim() || chat.busy) return
    // /login (what the CLI itself would say) opens the sign-in instead of asking the AI
    if (/^\/log ?in$/i.test(text.trim())) { act({ do: 'chat.signIn' }); text = ''; return }
    act({ do: 'chat.send', text })
    text = ''
  }
  /** Enter: an instant answer is taken, anything else goes to Pip */
  const enter = () => { if (!instant?.enter()) send() }
  const voice = voiceSend(() => {
    if (chat.busy) return false
    if (text.trim()) enter()
    // voice typing listens to the box you are in: out for a moment, so it does not go on with what Pip reads aloud
    box?.blur()
    setTimeout(() => box?.focus(), 400)
    return true
  })
  $effect(() => voice.stop)
  function dictate() { box?.focus(); if (sendVoice) voice.start(); act({ do: 'chat.dictate' }) }
  function speak(at: number) {
    speaking = speaking === at ? null : at
    act({ do: 'chat.say', at: speaking })
  }
  const when = (at: number) => (new Date(at).toDateString() === new Date().toDateString() ? '' : new Date(at).toLocaleDateString(locale(), { weekday: 'short', day: 'numeric', month: 'short' }) + ' ') + hhmm(at)
  const didLabel = ({ label: l }: Did) => t(`i.act.${l.key}`, { name: l.name || t('i.timer.name'), n: l.n ?? 0, time: l.at ? when(l.at) : l.seconds ? clock(l.seconds * 1000) : '' })
  const SUGGEST: [RegExp, string][] = [
    [/^(chrome|msedge|firefox|brave|opera|arc)$/i, 'page'],
    [/^(code|cursor|devenv|idea64|notepad\+\+)$/i, 'code'],
    [/^(windowsterminal|powershell|pwsh|cmd|wezterm-gui)$/i, 'error'],
    [/^(winword|outlook|onenote|notepad)$/i, 'text'],
    [/^excel$/i, 'sheet']
  ]
  const suggestion = $derived(chat.look ? SUGGEST.find(([re]) => re.test(chat.look!.process))?.[1] ?? 'any' : '')
</script>

<div class="page">
  <div class="page-head">
    <span class="page-title">{t('i.page.chat', { pip: name })}</span>
    <span class="muted who">{chat.provider}</span>
    {#if chat.messages.length}<button class="ghost" onclick={() => act({ do: 'chat.clear' })}><Icon name="trash" size={12} />{t('i.common.clear')}</button>{/if}
    <span class="page-time"></span><span class="pip-room"></span>
  </div>
  {#if !chat.ready}
    <div class="empty">{t('i.chat.needsKey', { name, provider: chat.provider })} <button class="ghost" onclick={() => act({ do: 'settings.open' })}>{t('i.chat.openSettings')}</button></div>
  {:else if chat.word}
    {@const w = chat.word}
    <div class="log word">
      <div class="muted">{w.doc ? t('i.word.fixesFor', { doc: w.doc }) : t('i.word.reading')}</div>
      {#if w.busy && !w.fixes.length}<div class="msg assistant thinking"><Orb />{t('i.word.readingAria', { name })}</div>{/if}
      {#if w.error}<div class="error">{w.error}</div>{/if}
      {#if w.done}<div class="done"><Icon name="check" size={13} />{t('i.word.done', { done: w.done })}</div>{/if}
      {#if !w.busy && !w.fixes.length && !w.error && !w.done}<div class="empty">{t('i.word.nothing')}</div>{/if}
      {#each w.fixes as f, i}
        <label class="fix"><input type="checkbox" checked={!skip.includes(i)} onchange={() => (skip = skip.includes(i) ? skip.filter(x => x !== i) : [...skip, i])} />
          <span><s>{f.find}</s> → <b>{f.replace}</b><small class="muted">{f.why}</small></span></label>
      {/each}
    </div>
    <div class="ask">
      <button class="ghost" onclick={() => { skip = []; act({ do: 'word.close' }) }}>{t('i.common.close')}</button>
      {#if w.fixes.length}<button class="wide go" disabled={w.busy || skip.length === w.fixes.length}
        onclick={() => { act({ do: 'word.apply', picks: w.fixes.map((_, i) => i).filter(i => !skip.includes(i)) }); skip = [] }}>{t('i.word.apply')}</button>{/if}
    </div>
  {:else if chat.windows}
    <div class="log picker">
      <div class="muted">{t('i.chat.whichWindow', { name })}</div>
      {#each chat.windows as w (w.hwnd)}
        <button class="win" onclick={() => act({ do: 'chat.look', hwnd: w.hwnd })}><b>{w.title}</b><span class="muted">{w.process}</span></button>
      {/each}
      <button class="ghost" onclick={() => act({ do: 'chat.look', hwnd: 0 })}>{t('i.common.cancel')}</button>
    </div>
  {:else}
    <div class="log" class:short={thinking} bind:this={list} aria-live="polite">
      {#if !chat.messages.length}
        <div class="empty">{t('i.chat.empty', { name })}</div>
        <!-- what Pip can do, to start with one click (an empty page that teaches) -->
        <div class="starters">
          {#each EXAMPLES as ex}<button class="ghost" onclick={() => { text = ex; box?.focus() }}>{ex}</button>{/each}
          <button class="ghost" onclick={() => act({ do: 'chat.windows' })}><Icon name="eye" size={12} />{t('i.chat.startLook')}</button>
          <button class="ghost" onclick={() => { text = t('i.chat.startExplainText'); box?.focus() }}><Icon name="chat" size={12} />{t('i.chat.startExplain')}</button>
          <button class="ghost" onclick={dictate}><Icon name="mic" size={12} />{t('i.chat.speak')}</button>
        </div>
      {/if}
      {#each chat.messages as m (m.at + m.role)}
        <div class="msg {m.role}">
          {#if m.look}<div class="seen"><Icon name="eye" size={11} />{m.look.title}</div>{/if}
          {#if m.role === 'assistant'}<div use:land={{ text: m.text, live: !reduced && m.at === live }}></div>{:else}{m.text}{/if}
          {#each m.actions ?? [] as d (d.id)}
            <div class="did {d.state}">
              {#if d.state === 'waiting'}
                <span>{didLabel(d)}</span>
                <button class="chip yes" onclick={() => act({ do: 'chat.answer', id: d.id, yes: true })}>{t('i.act.yes')}</button>
                <button class="ghost" onclick={() => act({ do: 'chat.answer', id: d.id, yes: false })}>{t('i.act.no')}</button>
              {:else}
                <Icon name={d.state === 'done' ? 'check' : 'close'} size={12} /><span>{didLabel(d)}</span>
                {#if d.undo}<button class="ghost" onclick={() => act({ do: 'chat.undo', id: d.id })}>{t('i.act.undo')}</button>
                {:else if d.state !== 'done'}<small class="muted">{t(`i.act.state.${d.state}`)}</small>{/if}
              {/if}
            </div>
          {/each}
          {#if m.role === 'assistant' && m.text && !(chat.busy && m === chat.messages.at(-1))}
            <button class="say" class:on={speaking === m.at} onclick={() => speak(m.at)} aria-label={speaking === m.at ? t('i.chat.stopReading') : t('i.chat.read')}><Icon name="speaker" size={11} /></button>
          {/if}
        </div>
      {/each}
      {#if thinking}<div class="msg assistant thinking" aria-hidden="true"><Orb />{t('i.chat.thinking', { name })}</div>{/if}
      {#if chat.error}<div class="error">{chat.error}{#if chat.signIn} <button class="ghost" onclick={() => act({ do: 'chat.signIn' })}>{t('i.chat.signIn')}</button>{/if}</div>{/if}
    </div>
    {#if thinking}<div class="stage" bind:this={stage} role="status" aria-label={t('i.chat.thinking', { name })}></div>{/if}
    {#if chat.look}
      <div class="attached">
        <Icon name="eye" size={12} /><span>{t('i.chat.sees', { name, title: chat.look.title })}</span>
        {#if /^winword$/i.test(chat.look.process)}<button class="chip" onclick={() => act({ do: 'word.check' })}>{t('i.chat.fixWord')}</button>
        {:else if !text}<button class="chip" onclick={() => (text = t(`i.chat.s.${suggestion}`))}>{t(`i.chat.s.${suggestion}`)}</button>{/if}
        <button class="ghost x" onclick={() => act({ do: 'chat.look', hwnd: 0 })} aria-label={t('i.chat.removeWindow')}><Icon name="close" size={11} /></button>
      </div>
    {/if}
    {#if extras}<Instant bind:this={instant} q={text} {extras} {act} pip={name} provider={chat.provider} {quick} onsend={w => send(w)} onset={w => { text = w; box?.focus() }} />{/if}
    <form class="ask" onsubmit={e => { e.preventDefault(); send() }}>
      <button type="button" class="tool" onclick={() => act({ do: 'chat.windows' })} title={t('i.chat.look')} aria-label={t('i.chat.look')}><Icon name="eye" size={13} /></button>
      <button type="button" class="tool" onclick={dictate} title={t('i.chat.speak')} aria-label={t('i.chat.speak')}><Icon name="mic" size={13} /></button>
      <textarea rows="1" bind:this={box} bind:value={text} placeholder={t('i.chat.message', { name })} aria-label={t('i.chat.message', { name })}
        oninput={e => voice.heard((e as unknown as InputEvent).isComposing)} oncompositionend={() => voice.heard(false)}
        onkeydown={e => {
          voice.key(e)
          if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); enter() }
          else if (e.key === 'Tab' && !e.shiftKey && instant?.shown()) { e.preventDefault(); send() } // ask Pip instead
        }}></textarea>
      <!-- one button: send, and while an answer arrives, stop -->
      <button type={chat.busy ? 'button' : 'submit'} class="go" disabled={!chat.busy && !text.trim()} aria-label={t(chat.busy ? 'i.common.stop' : 'i.chat.send')} onclick={chat.busy ? () => act({ do: 'chat.stop' }) : undefined}><Swap name={chat.busy ? 'stop' : 'send'} size={13} /></button>
    </form>
  {/if}
</div>

<style>
  .starters { display: flex; flex-wrap: wrap; justify-content: center; gap: 6px; margin-top: 8px; }
  .starters button { display: inline-flex; align-items: center; gap: 6px; font-size: 0.86em; padding: 5px 12px; border-radius: 999px; background: var(--sheet); box-shadow: var(--edge); }
  .who { font-size: 11px; }
  .log.short { height: 118px; }
  .stage { height: 62px; margin-bottom: 0; }
  .log { height: 190px; overflow-y: auto; display: flex; flex-direction: column; gap: 8px; padding: 2px 2px 8px; }
  .msg { position: relative; max-width: 85%; padding: 8px 12px; border-radius: 16px; line-height: 1.45; overflow-wrap: anywhere; animation: pop var(--fast) var(--ease); }
  .msg.user { align-self: flex-end; background: linear-gradient(color-mix(in srgb, var(--accent) 46%, transparent), color-mix(in srgb, var(--accent) 32%, transparent)); box-shadow: var(--edge), var(--lift); white-space: pre-wrap; border-end-end-radius: 5px; }
  .msg.assistant { align-self: flex-start; max-width: 94%; padding: 4px 30px 4px 6px; font-size: 1.14em; line-height: 1.5; }
  .msg.assistant:dir(rtl) { padding: 4px 6px 4px 30px; }
  .msg.assistant.thinking { display: flex; align-items: center; gap: 9px; padding-block: 2px; font-size: 1em; color: var(--muted); }
  .msg.assistant :global(p) { margin: 0 0 6px; }
  .msg.assistant :global(p:last-child) { margin: 0; }
  .msg.assistant :global(pre) { overflow-x: auto; }
  .did { display: flex; align-items: center; gap: 8px; width: fit-content; max-width: 100%; margin-top: 6px; padding: 4px 12px; border-radius: 12px; font-size: 12px; background: var(--sheet); box-shadow: var(--edge); }
  .did span { min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .did button { flex: none; font-size: 12px; }
  .did.done { color: var(--done); }
  .did.done span { color: var(--text); }
  .did.waiting { padding: 8px 12px; box-shadow: var(--edge), var(--lift); }
  .did.waiting span { white-space: normal; }
  .did.undone span, .did.declined span, .did.failed span { opacity: 0.6; }
  .chip.yes { background: var(--accent); color: var(--on-accent); padding: 5px 12px; }
  .seen { display: flex; align-items: center; gap: 4px; font-size: 11px; opacity: 0.8; margin-bottom: 4px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .say { position: absolute; inset-inline-end: 6px; top: 6px; width: 20px; height: 20px; padding: 0; border-radius: 50%; display: grid; place-items: center; background: none; opacity: 0.5; }
  .say:hover, .say.on { opacity: 1; }
  .say.on { color: var(--accent); }
  .error { color: var(--error); font-size: 12px; }
  .picker { gap: 4px; }
  .word { gap: 6px; }
  .fix { display: flex; gap: 8px; align-items: flex-start; padding: 6px 8px; border-radius: 10px; background: color-mix(in srgb, var(--text) 6%, transparent); }
  .fix span { display: flex; flex-direction: column; gap: 2px; overflow-wrap: anywhere; }
  .fix s { color: var(--error); }
  .fix b { color: var(--done); font-weight: 500; }
  .fix input { margin-top: 1px; }
  .done { display: flex; gap: 6px; align-items: center; color: var(--done); }
  .ask .wide { width: auto; border-radius: 12px; padding: 0 16px; margin-inline-start: auto; }
  .win { display: flex; justify-content: space-between; gap: 12px; text-align: start; background: none; border-radius: 10px; padding: 7px 10px; }
  .win b { font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .win:hover { background: color-mix(in srgb, var(--text) 8%, transparent); }
  .attached { display: flex; align-items: center; gap: 6px; font-size: 12px; margin-bottom: 6px; animation: pop var(--fast) var(--ease); }
  .attached span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; min-width: 0; }
  .chip { border-radius: 999px; padding: 3px 10px; font-size: 11px; background: color-mix(in srgb, var(--accent) 25%, transparent); white-space: nowrap; }
  .x { margin-inline-start: auto; padding: 2px 6px; }
  .ask { display: flex; gap: 6px; align-items: flex-end; margin-bottom: 8px; }
  /* the message box is one piece: what you type, and its buttons inside it */
  form.ask { gap: 2px; padding: 4px; border-radius: 21px; background: var(--sheet); box-shadow: var(--edge), var(--lift); transition: box-shadow var(--quick); }
  form.ask:has(textarea:focus) { box-shadow: var(--focus); }
  .ask textarea { flex: 1; min-width: 0; resize: none; max-height: 80px; field-sizing: content; font: inherit; line-height: 18px; color: inherit; background: none; border: 0; outline: 0; padding: 8px 10px; }
  .ask button { border-radius: 50%; width: 34px; height: 34px; display: grid; place-items: center; padding: 0; flex: none; }
  .ask .tool { background: none; color: var(--muted); }
  .ask .tool:hover:not(:disabled) { background: var(--surface2); color: var(--text); }
  .ask .go, .ask .go:hover:not(:disabled) { background: var(--accent); color: var(--on-accent); box-shadow: var(--raise); }
  .ask .go:disabled { opacity: 0.4; }
  @keyframes pop { from { opacity: 0; transform: translateY(4px) scale(0.98); } }
  @media (prefers-reduced-motion: reduce) { .msg, .attached { animation: none; } }
</style>
