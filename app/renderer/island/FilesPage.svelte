<script lang="ts">
  // Files: the shelf (drop files on the island to keep them here; drag them out into any app; click to open) and the
  // phone drop: a QR code your phone's camera opens, with soft radar rings while it waits (animation #14).
  import { scale } from 'svelte/transition'
  import { backOut } from 'svelte/easing'
  import type { Action, ExtrasState } from '../../shared/extras'
  import Icon from './Icon.svelte'
  import { t } from '../i18n.svelte'
  import { hhmm } from './pages'
  import { undo } from './undo.svelte'

  let { extras, now, act, reduced }: { extras: ExtrasState; now: number; act: (a: Action) => void; reduced: boolean } = $props()
  const drop = $derived(extras.drop)
  // what an undo offer is holding back stays out of sight until it is settled
  const shelf = $derived(extras.shelf.filter(f => !undo.hides(`shelf:${f.path}`)))
  // a file without a picture: a document with its extension, not a folder
  const ext = (name: string) => /\.([a-z0-9]{1,5})$/i.exec(name)?.[1]?.toUpperCase() ?? ''
  // the phone drop's troubleshooting steps, in place of its text while open
  let help = $state(false)
  const HELP = ['wifi', 'vpn', 'android', 'iphone', 'firewall', 'router', 'again'] as const
  const size = (b: number) => (b > 1048576 ? `${(b / 1048576).toFixed(1)} MB` : `${Math.max(1, Math.round(b / 1024))} KB`)
</script>

<div class="page">
  <div class="page-head">
    <span class="page-title">{t('i.page.files')}</span>
    {#if !drop}<button class="ghost" title={t('i.files.snipHint')} onclick={() => act({ do: 'snip' })}><Icon name="snip" size={14} />{t('i.files.snip')}</button>{/if}
    {#if !drop}<button class="ghost" onclick={() => act({ do: 'drop.start' })}><Icon name="phone" size={14} />{t('i.files.phone')}</button>{/if}
    {#if shelf.length && !drop}<button class="ghost" onclick={() => undo.offer(t('i.undo.shelf'), { hides: 'shelf', commit: () => act({ do: 'shelf.clear' }) })}>{t('i.files.clearAll')}</button>{/if}
    <span class="page-time">{hhmm(now)}</span><span class="pip-room"></span>
  </div>

  {#if drop}
    <div class="drop">
      <div class="qr" class:radar={!drop.connected && !reduced}>
        <img src={drop.qr} alt={t('i.files.qr')} />
        {#if drop.connected}<span class="ok"><Icon name="check" size={18} /></span>{/if}
      </div>
      {#if help}
      <div class="drop-text">
        <div class="title">{t('i.files.helpTitle')}</div>
        <ol class="help">{#each HELP as k (k)}<li>{t(`i.files.help.${k}`)}</li>{/each}</ol>
        <button onclick={() => (help = false)}>{t('i.common.close')}</button>
      </div>
      {:else}
      <div class="drop-text">
        <div class="title">{drop.connected ? t('i.files.connected') : t('i.files.scan')}</div>
        <div class="muted">{t('i.files.how')}</div>
        {#if drop.blocked && !drop.connected}
          <div class="warn">{drop.blocked === 'public' ? t('i.files.public') : t('i.files.firewall')}
            <button onclick={() => act({ do: drop.blocked === 'public' ? 'drop.network' : 'drop.allow' })}>{drop.blocked === 'public' ? t('i.files.makePrivate') : t('i.files.allow')}</button></div>
        {/if}
        <button class="link small" onclick={() => (help = true)}>{t('i.files.notWorking')}</button>
        {#if drop.received}<div>{t('i.files.received', { n: drop.received })}</div>{/if}
        <div class="muted small">{t('i.files.stops', { n: Math.max(1, Math.round((drop.expiresAt - now) / 60000)) })}</div>
        <button onclick={() => act({ do: 'drop.stop' })}>{t('i.common.stop')}</button>
      </div>
      {/if}
    </div>
  {:else if !shelf.length}
    <div class="dropzone"><Icon name="download" size={22} /><b>{t('i.files.dropTitle')}</b><span class="muted">{t('i.files.dropSub')}</span></div>
  {:else}
    <div class="shelf">
      {#each shelf as f (f.path)}
        <div class="file" draggable="true" title={f.path} role="button" tabindex="0"
          in:scale={{ start: 0.6, duration: reduced ? 0 : 420, easing: backOut }}
          ondragstart={e => { e.preventDefault(); act({ do: 'shelf.drag', path: f.path }) }}
          onclick={() => act({ do: 'shelf.open', path: f.path })}
          onkeydown={e => e.key === 'Enter' && act({ do: 'shelf.open', path: f.path })}>
          {#if f.icon}<img src={f.icon} alt="" />{:else}<span class="noicon"><Icon name="read" size={26} />{#if ext(f.name)}<b>{ext(f.name)}</b>{/if}</span>{/if}
          <span class="name">{f.name}</span>
          <span class="muted small">{size(f.size)}</span>
          <span class="tools">
            <button class="ghost" title={t('i.files.reveal')} aria-label={t('i.files.reveal')} onclick={e => { e.stopPropagation(); act({ do: 'shelf.reveal', path: f.path }) }}><Icon name="folder" size={12} /></button>
            <button class="ghost" title={t('i.files.remove')} aria-label={t('i.files.remove')} onclick={e => { e.stopPropagation(); undo.offer(t('i.undo.file'), { hides: `shelf:${f.path}`, commit: () => act({ do: 'shelf.remove', path: f.path }) }) }}><Icon name="close" size={12} /></button>
          </span>
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .dropzone { display: flex; flex-direction: column; align-items: center; gap: 4px; padding: 18px; margin-bottom: 8px; border: 1.5px dashed var(--stroke);
    border-radius: var(--r-l); color: var(--muted); text-align: center; }
  .dropzone b { color: var(--text); }
  .dropzone span { font-size: 0.85em; }
  .shelf { display: flex; gap: 8px; overflow-x: auto; padding: 3px 2px 12px; }
  .file { position: relative; flex: none; width: 96px; display: flex; flex-direction: column; align-items: center; gap: 4px; padding: 24px 6px 8px; border-radius: var(--r-xl); background: var(--sheet); box-shadow: var(--edge), var(--lift); cursor: pointer; animation: float 3.2s steps(8, jump-none) infinite; }
  .file:nth-child(2n) { animation-delay: -1.6s; }
  .file:hover { background: var(--sheet) var(--surface1); }
  .file img { width: 56px; height: 56px; object-fit: cover; border-radius: 8px; }
  .noicon { position: relative; width: 56px; height: 56px; display: grid; place-items: center; color: var(--muted); }
  .noicon b { position: absolute; bottom: 4px; padding: 0 4px; border-radius: 4px; font-size: 10px; letter-spacing: 0.04em; background: var(--accent); color: var(--on-accent); }
  .name { max-width: 100%; font-size: 0.85em; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .small { font-size: 0.78em; }
  .warn { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; color: var(--question); font-size: 0.85em; }
  .tools { position: absolute; top: 2px; inset-inline-end: 2px; display: flex; opacity: 0.45; }
  .file:hover .tools, .file:focus-within .tools { opacity: 1; }
  .tools button { padding: 3px; }
  @keyframes float { 50% { transform: translateY(-3px); } }
  @media (prefers-reduced-motion: reduce) { .file { animation: none; } }

  .drop { display: flex; gap: 18px; align-items: center; padding-bottom: 8px; }
  .qr { position: relative; flex: none; width: 150px; height: 150px; border-radius: 16px; background: #fff; display: grid; place-items: center; box-shadow: 0 10px 30px rgba(0, 0, 0, 0.45); }
  .qr img { width: 134px; height: 134px; image-rendering: pixelated; }
  .qr.radar::before, .qr.radar::after { content: ''; position: absolute; inset: -2px; border-radius: 18px; border: 2px solid var(--running); animation: ring 2.8s cubic-bezier(0.15, 0.6, 0.3, 1) 6; /* about 17 s, then still: no repaints for the hour the link lives */ pointer-events: none; }
  .qr.radar::after { animation-delay: 1.4s; }
  @keyframes ring { 0% { transform: scale(1); opacity: 0.9; } 100% { transform: scale(1.1); opacity: 0; } }
  .ok { position: absolute; inset-inline-end: -8px; bottom: -8px; width: 30px; height: 30px; border-radius: 50%; background: var(--done); color: #fff; display: grid; place-items: center; }
  .drop-text { display: flex; flex-direction: column; gap: 6px; align-items: flex-start; }
  .title { font-weight: 600; }
  .link { background: none; padding: 0; color: var(--muted); text-decoration: underline; text-underline-offset: 2px; }
  .link:hover { color: var(--text); }
  .help { margin: 0; padding-inline-start: 1.2em; max-height: 150px; overflow-y: auto; font-size: 0.82em; display: flex; flex-direction: column; gap: 4px; }
</style>
