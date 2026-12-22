# Pebble Native: the Rust rebuild

Pebble rebuilt as a native Windows app in Rust, with every feature, screen, animation and behaviour of the Electron
Pebble (0.5.3), or better. No web view, no Node, no .NET. English first; Arabic and other languages come after
parity.

It ships as **Pebble Native (beta)**, "experimental" until 0.8: a separate app that installs next to the current Pebble, released on
GitHub as pre-releases and shown on the website as a beta until it's ready for daily use.

## Why

The prototypes (`prototypes/COMPARISON.md`, December 2026) measured the island alone:

| | Electron Pebble | Native Rust prototype |
| --- | --- | --- |
| Program | 116 MB installer | 623 KB |
| Memory | about 370 MB | 42.5 MB |
| First frame | about 1–2 s | 84 ms |

**Budgets for the full app:**

| | Budget |
| --- | --- |
| Program | under 15 MB (Piper voices stay an optional download) |
| Memory | under 80 MB at rest with the island, hub and connectors running; under 150 MB with Settings open |
| CPU at rest | none (frames only when something moves) |
| First frame | under 150 ms |

## Decisions (agreed with Yousef, 4 December 2026)

- **A separate app:**
  - name **Pebble Native**, executable `PebbleNative.exe`, app id `dev.pebble.native`;
  - data in `%APPDATA%\Pebble Native`, agent hub on port **47911**, phone drop on 47912;
  - its own hook token and hook markers (`pebble-native`).
  - It can be installed next to Pebble. Only one should run at a time: both use the top of the screen and the same shortcuts. If Pebble is running, Native says so.
  - **Settings → Import from Pebble** copies settings, notes, to-dos, themes, outfits and history once.
- **Same repo:** the code lives in `native-rs/`, and work happens on the `native-rs` branch, merged to `main` at each milestone. Releases are tagged `native-v0.N.0` and marked as pre-releases, so the current Pebble's auto-update, Store and winget releases are untouched.
- **Connectors are rewritten in Rust**, all 11 built-ins: GitHub, weather, calendar, live scores, news, countdowns, local servers, watch a value, DeepSeek balance, webhook, Windows apps (Teams, Zoom, OBS windows). Third-party JS connectors aren't supported in Native; this is documented.
- **Early experimental builds:** a pre-release after each milestone, on GitHub and the website, labelled experimental.

## Architecture

**One process, one executable** (`PebbleNative.exe`): the app, the agents' hook commands (`PebbleNative.exe hook …`), the `pebble` CLI (`notify`, `ask`) and the MCP server (`PebbleNative.exe mcp`). This replaces `pebble-native.exe` and the Node scripts.

**Threads:**
- the UI thread: Win32 messages, rendering, input;
- a tokio runtime: the HTTP servers, network calls, connectors, file watching;
- a few dedicated worker threads: audio meters, the media session, sensors.

They talk through channels. The UI thread owns the app state; everything else sends it events.

**Workspace crates (`native-rs/crates/`):**

| Crate | Does | Replaces |
| --- | --- | --- |
| `pebble-core` | settings (serde, validated, the same JSON shape), store with file watching, themes (`themes/*.json` reused), i18n (reads `i18n/en.json`: same keys), logging with token redaction, DPAPI secrets | `app/main/store.ts`, `log.ts`, `app/shared/settings.ts` |
| `pebble-state` | the agent session reducer, asks and answers, history, usage windows, today's summary: pure, fully tested | `app/shared/state.ts`, `today.ts`, `ipc.ts` |
| `pebble-agents` | the hub (HTTP on 127.0.0.1 with a token), hook installers for Claude Code, Codex, Gemini CLI, Cursor, OpenCode, Aider; DeepSeek Harness log watcher; Claude plan usage; background sessions (`claude agents --json`); reply typing and jump to terminal; the VS Code extension link | `app/main/agents/*`, `native/Hooks.cs`, `Mcp.cs` |
| `pebble-win` | Windows services: audio and mixer (WASAPI), media (GSMTC), windows, foreground and full screen, UI Automation, OCR, capture, radios, power mode, sensors (GPU, temperatures), accessory batteries (Bluetooth, controllers, Razer, Logitech), keyboard layout, Caps Lock, mic mute, clipboard (with password-manager exclusion), drag files out, toasts, dictation, speech | `native/*.cs`, parts of `app/main/index.ts` |
| `pebble-extras` | music and lyrics (LRCLIB), clipboard history, shelf, phone drop (HTTP, QR, firewall), focus timer and sounds, timers, to-dos and reminders, notes, water and stand-up, prayer times, screen time, focus guard, Fix in Word, chat apps bridge | `app/main/extras/*`, `prayer.ts`, `today.ts`, `chatapps.ts` |
| `pebble-quick` | Pip's instant answers: sums, units, currencies (Frankfurter), time zones, colours, clipboard tools, Unix times, timers from words: pure and tested | `app/shared/quick*.ts` |
| `pebble-ai` | chat providers (Pollinations, Anthropic, OpenAI, Google, DeepSeek, Claude Code CLI, Codex CLI) with streaming, models list, Look (a window's text and picture), Piper voices (download, verify, speak) | `app/main/ai/*`, `voices.ts` |
| `pebble-connectors` | the 11 built-in connectors in Rust, with the same widgets (card, chip, activity), schedules and secrets | `plugins/*`, `app/main/connectors/*` |
| `pebble-ui` | the UI toolkit (below) | Svelte, CSS, Chromium |
| `pebble-island` | the island: modes, springs, Pip, effects, every page, peeks, game strip | `app/renderer/island/*` |
| `pebble-windows` | Settings, the welcome tour, the Pip gallery, the focus guard page | `app/renderer/settings`, `welcome`, `guard`, `pip-gallery` |
| `pebble-app` | the binary: single instance, tray, startup, updater, diagnostics, CLI commands, wiring it all | `app/main/index.ts`, `tray.ts`, `updater.ts` |

**The UI toolkit (`pebble-ui`).** Pebble's look is custom everywhere, so one small toolkit draws all of it:
- **Drawing:** Direct2D. The island uses its software target: the hardware one spends about 200 ms creating a Direct3D device at start (measured in M0: 320 ms first frame against 80 ms), and the island is small.
- **Text:** DirectWrite, with Windows' own shaping, so Arabic and right-to-left later come almost free.
- **The island window:** stays a per-pixel layered window, as in the prototype, so Windows passes clicks through its clear pixels. Direct2D draws into its bitmap.
- **Other windows:** Settings and the welcome tour use a normal composited window.
- **Layout:** flexbox, via the `taffy` crate.
- **Widgets:** text, button, toggle, segmented choice, slider, text field (with IME, selection, clipboard and undo), list, scroll view with momentum, tabs, menu, tooltip, colour picker, Markdown view (via `pulldown-cmark`), image, QR.
- **Motion:** springs (ported from `spring.ts`) and timelines, with reduced motion respected; frames are drawn only while something moves.
- **Theming:** the theme's tokens; contrast themes follow Windows.
- **Accessibility:** UI Automation through the `accesskit` crate. Keyboard focus, Tab order and screen-reader names match today's.

Each of these is checked in a spike in milestone 0 before anything is built on it.

## Milestones

Each milestone ends with tests passing, a live check on this PC, screenshots, and an experimental pre-release.

| Milestone | Contents | Release |
| --- | --- | --- |
| **M0 Foundations** | workspace and CI (build, clippy, tests); toolkit spikes: Direct2D into the layered window, DirectWrite text, `taffy` layout, `accesskit`, text input with IME; core (settings, themes, en.json, logging, secrets); single instance, tray, installer (per-user NSIS) and updater (GitHub pre-releases, ed25519-signed, so updates are verified even before code signing); release workflow for `native-v*` tags | none |
| **M1 Island and agents** | the island's modes and springs (resting, medium, open, tucked, split, peeks); Pip's moods, blinks and jelly; the hub and hooks for all 6 agents plus DeepSeek Harness; the Agents page (sessions, steps, diff, ask, plan, history, usage ring); answering by click, Tab/Enter or Ctrl+Alt+Y/N; replies typed into the terminal; jump to terminal; background sessions; Claude plan usage and warnings; toasts; the `pebble` CLI and MCP | **native-v0.1.0** |
| **M2 Your day** | Home; Music (any player, timed lyrics, per-app volume, the wave); Files (shelf, drag in and out, snips with OCR); Clipboard; Notes and To-do with reminders; Focus (timer, sounds, guard); named timers; water and stand-up; prayer times; screen time; quick controls (volume, mic, power mode, Wi-Fi, Bluetooth) | **native-v0.2.0** |
| **M3 Pip's page** | chat with every provider and streaming; instant answers (the whole `pebble-quick`); explain and summarize; Look at a window; read aloud (Windows voices and Piper natural voices); dictation | **native-v0.3.0** |
| **M4 Connectors and PC** | all 11 connectors; the Widgets page, chips and live activities; the game strip (GPU, temperatures, Ctrl+Alt+G) and game mode; accessory batteries and their peeks; device, Caps Lock, keyboard, mute and network peeks; low disk warning; rest levels (away, games, battery) | **native-v0.4.0** |
| **M5 Settings and Pip** | every Settings tab and its search; the welcome tour; themes and the theme editor; Pip's looks, outfits (including your own SVG), skins (embers, frost, vines) and achievements; shortcuts; Import from Pebble | **native-v0.5.0** |
| **M6 The rest** | phone drop (QR, firewall, troubleshooting steps); the chat apps bridge (browser extension, Claude app); Fix in Word; diagnostics; Report a problem (added in Pebble after 0.5.3, see below); the updater's UI; minimal island, positions, floating style, multi-monitor; confetti, hearts, waves and every remaining effect | **native-v0.6.0** (beta) |
| **M7 Ready** | parity audit against Pebble 0.5.3 (`PARITY.md`, every feature ticked); performance pass against the budgets; accessibility pass (Narrator, keyboard only, contrast themes); a week of daily use; fixes. Then Yousef decides: Native becomes Pebble, or stays experimental | **native-v1.0.0-rc** |
| **Later** | Arabic and right to left (DirectWrite bidi, mirrored layouts, `ar.json`), other languages, the Microsoft Store (MSIX) and winget, code signing | — |

## How the work is done

- **Lead (Claude, Opus):** the architecture, `pebble-ui`, the island, reviews of everything, live checks, releases.
- **Agents in parallel** on separate crates with fixed interfaces:
  - Opus or Sonnet for `pebble-win` services, connectors, `pebble-quick`, `pebble-ai` and prayer times;
  - Haiku for running and watching workflows, mechanical ports of tests and string tables, and CI.
  - Each agent owns its own files, so two agents never edit the same file.
- **Tests:**
  - every vitest test of shared logic is ported to Rust (the reducer, quick answers, settings validation, prayer, connector parsers, batteries);
  - hook round-trips run against the real hub;
  - every view renders to PNG (`--shots`) and is compared with reference images;
  - CI enforces the size and startup budgets.
- **Parity:** `native-rs/PARITY.md` lists every feature of Pebble 0.5.3 (from the README, Settings and the island's pages) with its status, updated as work lands.
- **Live checks:** each milestone is run on this PC, screenshots are taken, and the island is compared next to Pebble.

## Releases and the website

- **GitHub:** pre-releases tagged `native-v0.N.0` with `PebbleNative-Setup-0.N.0.exe` and notes: what's in, what's missing, known issues.
- **Website:** a "Pebble Native (experimental)" section with its own download button, the latest pre-release, a clear experimental badge, and the list of what isn't there yet. Updated with each release, in English for now.
- **Feedback:** a GitHub issue label `native`, and a "Report a problem" link in Native's tray menu (from M6, the full Report a problem section below).

## Changes to Pebble after 0.5.3

Pebble keeps getting new features while Native is built. Each one is added here, to the milestone it fits, with a row in `PARITY.md`. One that lands after its milestone is finished goes to `CHANGES-QUEUE.md` instead, to be done in the next milestone.

| Change in Pebble | Milestone | What Native needs |
| --- | --- | --- |
| **Report a problem** (Settings → Advanced, and the tray) | M6 | Choose a kind (crash, slow or stutters, something doesn't work, other) and describe it. Optionally add the diagnostics and the last 60 log lines, with the user folder written as `~`. It opens GitHub's problem form (`.github/ISSUE_TEMPLATE/problem.yml`) filled in through the link, kept under 7,500 characters by dropping the oldest log lines. Nothing is sent from the app. Native's version says "Pebble Native x.y.z" and uses its own form (`problem-native.yml`). Both forms label the issue `bug`, plus `electron` or `rust` for the app. Once the issue is posted, a GitHub Action (`.github/workflows/tidy-issue.yml`) has Pip's free AI (Pollinations, no key) write its title after the kind and fix the description's spelling, keeping the original under it; it asks up to 6 times over about 8 minutes, and without a good answer the issue stays as written. Nothing to do in the app. Also: a crashed window reloads by itself (at most once every 10 s); crashes, uncaught errors and a run that didn't end through Quit go in the log. |

## Risks

| Risk | What we do about it |
| --- | --- |
| The UI toolkit is the largest piece (text input, IME, scrolling, accessibility) | Spikes in M0 before building on it; text input and `accesskit` early; Settings can fall back to a simpler layout if needed |
| Matching Svelte's polish by hand | Reference screenshots from Pebble for every view; side-by-side comparisons each milestone |
| Win32 and WinRT details (toasts need an app id and a Start-menu shortcut; drag-out needs OLE; the per-monitor DPI) | Each is ported from what already works in `native/*.cs` and `app/main` |
| Antivirus flags a new unsigned exe | Same as today: report false positives; code signing when available |
| Time and usage limits | Milestones are independent releases, so work can pause between them without leaving anything half-done |
| Two islands at once | Native detects a running Pebble and says so; separate ports, tokens and hooks keep them from clashing |
