# Pebble Native in the Microsoft Store: the first submission

Made by hand in Partner Center. The texts and captions are in [listing.json](listing.json), the pictures in `en/` and `ar/`
(1920×1080; `npm run store-shots -- native <shots> <this folder>` in the main branch redraws them).

**Choose "Private audience" the first time.** A product that was public once can never go back to private.

| Page | Answer |
| --- | --- |
| Product type, name | MSIX or PWA app, "Pebble Native" |
| Visibility | Private audience: your tester group |
| Price | Free, no trial |
| Category | Productivity |
| Privacy policy | https://github.com/YousefYGhanem/Pebble/blob/main/PRIVACY.md |
| Website | https://github.com/YousefYGhanem/Pebble |
| Support | https://github.com/YousefYGhanem/Pebble/issues |
| Does it access, collect or transmit personal information? | Yes (what you type to Pip goes to the AI you choose; your city goes to the weather service) |
| Generative AI | Yes: tick it (Pip's chat) |
| Depends on non-Microsoft drivers or services | No |
| Languages | English and Arabic pages; the app has nine |
| Package | `PebbleNative-<version>-store.msix`, unsigned: the Store signs it |

The age questionnaire is yours to answer. Facts for it: a utility, no violence or gambling, no purchases, no chat between
people, no location sharing; it has an AI chat and opens web links.

After the name is reserved, **Product identity** shows the package's name and publisher. `installer/build-msix.ps1` must
build with exactly those.

**Why `runFullTrust`:**

> Pebble Native is a desktop (Win32) app written in Rust. It draws an always-on-top window, reads what is playing and each
> app's volume, shows hardware readings, and adds hooks to the coding agents the user switches on, so they can report to it on
> this PC. These need a full-trust desktop process.

**Notes for certification:**

> No account or sign-in is needed. After starting, a small island appears at the top centre of the main screen; point at it
> to open it. Settings: the tray icon, or the gear on the Home page. To try the AI chat, open Pip's page (Ctrl+Alt+K) and type a
> question: the free provider needs no account.
> Coding agents (Claude Code and others) are optional; everything else works without them.
> Starting with Windows is off until the user turns it on. The app starts cmd, PowerShell or an agent's own command only for
> features the user uses: chatting through Claude Code or Codex, and opening a terminal.
> Pebble Pet, by the same developer, is the earlier version built on Electron. They are separate apps; use one at a time.
