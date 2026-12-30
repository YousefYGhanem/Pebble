<script lang="ts">
  import type { Feature } from '../../content/types'
  import { contentOf, site } from '../lib/i18n.svelte'
  import { ticker } from './ticker.svelte'

  // One question card in each of the app's languages. The words are the app's own (i18n/<id>.json: language.name,
  // i.ask.wantsTo, i.ask.deny, i.ask.allow); each language names itself, so they are not in the content files.
  let { f }: { f: Feature } = $props()
  const LANGS = [
    { id: 'en', name: 'English', wants: [' wants to use '], deny: 'Deny', allow: 'Allow' },
    { id: 'es', name: 'Español', wants: [' quiere usar '], deny: 'Denegar', allow: 'Permitir' },
    { id: 'fr', name: 'Français', wants: [' veut utiliser '], deny: 'Refuser', allow: 'Autoriser' },
    { id: 'de', name: 'Deutsch', wants: [' möchte ', ' verwenden'], deny: 'Ablehnen', allow: 'Erlauben' },
    { id: 'ar', name: 'العربية', wants: [' يريد استخدام '], deny: 'ارفض', allow: 'اسمح' },
    { id: 'pt-BR', name: 'Português (Brasil)', wants: [' quer usar '], deny: 'Negar', allow: 'Permitir' },
    { id: 'tr', name: 'Türkçe', wants: [', ', ' kullanmak istiyor'], deny: 'Reddet', allow: 'İzin ver' },
    { id: 'ru', name: 'Русский', wants: [' хочет использовать '], deny: 'Отклонить', allow: 'Разрешить' },
    { id: 'zh-CN', name: '简体中文', wants: [' 想使用 '], deny: '拒绝', allow: '允许' }
  ]
  const tick = ticker(2200)
  // starts with a language the page itself is not in
  const at = $derived((tick.n + 1) % LANGS.length)
  const l = $derived(LANGS[at]!)
  const project = $derived(contentOf(site.lang).demo.project)
</script>

<div class="lang" use:tick.watch>
  <div class="card" aria-hidden="true">
    {#key l.id}
      <div class="in" lang={l.id} dir={l.id === 'ar' ? 'rtl' : 'ltr'}>
        <span class="glyph">?</span>
        <span class="txt"><bdi><b>{project}</b></bdi>{l.wants[0]}<bdi>Bash</bdi>{l.wants[1] ?? ''}</span>
        <span class="btns"><i>{l.deny}</i><i class="go">{l.allow}</i></span>
      </div>
    {/key}
  </div>
  <div class="names" role="group" aria-label={f.title}>
    {#each LANGS as x, i (x.id)}
      <button type="button" lang={x.id} class:on={i === at} aria-pressed={i === at} onclick={() => (tick.n = i + LANGS.length - 1)}>{x.name}</button>
    {/each}
  </div>
</div>

<style>
  .lang { display: grid; grid-template-columns: minmax(0, 1fr); gap: 1.3rem; }
  .card {
    padding: 1rem 1.1rem; border-radius: 1.6rem; overflow: hidden;
    background: radial-gradient(16rem 9rem at 12% 0%, rgb(245 158 11 / 0.24), transparent 70%), linear-gradient(180deg, #1b1a24, #0c0b11);
    box-shadow: inset 0 0 0 1px rgb(245 158 11 / 0.28), 0 18px 50px -12px rgb(0 0 0 / 0.8);
  }
  .in { display: flex; flex-wrap: wrap; align-items: center; gap: 0.7rem; min-block-size: 5.6rem; animation: in 0.5s var(--spring) both; }
  @keyframes in { from { opacity: 0; translate: 0 0.6rem; filter: blur(4px); } }
  .glyph { display: grid; place-items: center; inline-size: 1.5rem; block-size: 1.5rem; border-radius: 50%; background: #f59e0b; color: #0c0b11; font-weight: 800; font-size: 0.85rem; flex: none; }
  .txt { flex: 1; min-inline-size: 0; }
  .btns { display: flex; gap: 0.5rem; flex: 1 0 100%; }
  .btns i { flex: 1; text-align: center; font-style: normal; font-size: 0.9rem; padding: 0.4rem 0.8rem; border-radius: 999px; background: #2a2934; }
  .btns .go { background: #7c5cff; color: #fff; }
  .names { display: flex; flex-wrap: wrap; justify-content: center; gap: 0.45rem; }
  button { font: inherit; font-size: 0.88rem; min-block-size: 2rem; padding: 0.25rem 0.9rem; border: 1px solid var(--stroke); border-radius: 999px; background: rgb(255 255 255 / 0.03); color: var(--muted); cursor: pointer; transition: background 0.3s, color 0.3s, border-color 0.3s; }
  button:hover { color: #fff; }
  button.on { background: rgb(255 255 255 / 0.12); border-color: rgb(255 255 255 / 0.22); color: #fff; }
  button:focus-visible { outline: 2px solid var(--lavender); outline-offset: 2px; }
  @media (prefers-reduced-motion: reduce) { .in { animation: none; } }
</style>
