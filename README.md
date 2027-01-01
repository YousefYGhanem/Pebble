# Pebble

A notch-style island for Windows that follows your AI coding agents and answers their questions from the top of your
screen. Free and open source (MIT). **Website:** [yousefyghanem.github.io/Pebble](https://yousefyghanem.github.io/Pebble/)

| Working | Needs you | Plan review | Done, reply |
| --- | --- | --- | --- |
| ![](docs/screens/open.png) | ![](docs/screens/question.png) | ![](docs/screens/plan.png) | ![](docs/screens/reply.png) |

**Install:** get it from the [Microsoft Store](https://apps.microsoft.com/detail/9PJNR7CT4ZN7) (listed as Pebble Pet; the
Store keeps it up to date), or download `Pebble-Setup-<version>.exe` from
[Releases](https://github.com/YousefYGhanem/Pebble/releases) (Windows 10/11, no admin rights). It updates itself, and
installs an update only once its signature (the version and the installer's hash) checks out; the installer is not
code-signed yet, so Windows asks once (More info → Run anyway). Uninstalling takes Pebble out of every agent
and shell again. Releasing: [docs/RELEASING.md](docs/RELEASING.md).

```
npm install
npm run build:native   # native/publish (and native/out) pebble-native.exe: needs the .NET 10 SDK + Visual Studio C++ tools
npm run dev        # Electron + Vite with hot reload (main-process changes restart the app)
npm run app        # builds and starts the real Pebble.exe (dist/win-unpacked), as installed copies run
npm run icon       # redraws the icons from scripts/pearl-icon.html (.ico files for the exe, tray and windows)
npm test           # vitest (on Windows also runs the real PowerShell hooks and the CLI)
npm run typecheck  # svelte-check over all TypeScript and Svelte
npm run capture    # renders every test scene off-screen into docs/screens
npm run dist       # the installer in dist/ (npm run release publishes it to GitHub Releases)
npm run pack:extensions  # browser and VS Code extension packages for the stores (docs/STORES.md)
```

## The look

Pip lights the island from inside: blue while an agent works, amber when one needs you, green when it is done, red when it
stopped, the album's colours while music plays. A light runs round the edge while an agent works or Pip thinks (not with
Windows' animations off). A theme sets how strong the light is (`light`).

**Pebble Native** (beta) is the same app rebuilt in Rust, without Electron (one process, about 77 MB after a fresh start,
about 4% of one CPU core while an agent works): branch
[native-rs](https://github.com/YousefYGhanem/Pebble/tree/native-rs/native-rs), downloads under the `native-v*`
[releases](https://github.com/YousefYGhanem/Pebble/releases?q=native&expanded=true).

## Agents

On start Pebble connects every agent it finds on this PC (Claude Code always: it also runs inside the Claude app).
Switch one off in Settings → Agents to take Pebble out of it (it stays off), or run `npm run hooks:remove` to take Pebble out of all.
Restart agent sessions that were already running.

| Agent | What the island shows | Answer from the island | How Pebble connects |
| --- | --- | --- | --- |
| **Claude Code** | everything below, + session and weekly usage | permissions, questions, plans, replies after it stops | HTTP hooks + `pebble-native hook window/reply/status` in `~/.claude/settings.json` (your own status line keeps working: Pebble runs it inside its own and puts it back when removed) |
| **Codex** | prompt, steps, done, session and weekly usage (from its session files) | (asks in its own UI) | curl hooks in `~/.codex/hooks.json` |
| **Gemini CLI** | prompt, steps, diff, answer, "needs you" | (asks in its own terminal) | `pebble-native hook relay` in `~/.gemini/settings.json` |
| **Cursor** (editor agent and `cursor-agent`) | prompt, commands, edits, answer | (asks in its own UI) | `pebble-native hook relay` in `~/.cursor/hooks.json` (observing hooks only) |
| **OpenCode** (any model, DeepSeek too) | prompt, steps, answer, model, "needs you" | (asks in its own UI) | a plugin file `~/.config/opencode/plugins/pebble.js` |
| **Aider** | "Aider is waiting for you" | — | `notifications-command` in `~/.aider.conf.yml` (your own one wins) |
| **DeepSeek Harness** | prompt, steps, answer, "needs you", errors, tokens this session and this week | (asks in its own window) | nothing installed: Pebble reads its session logs in `~/.dsh/sessions` |
| **Any MCP agent** | your agent's messages and questions | questions (`ask_user`) | `claude mcp add pebble -- "<path>\native\out\pebble-native.exe" mcp` (or your agent's MCP config) |

Why only Claude Code is answered from the island: Gemini's permission hook can only observe; Cursor treats a missing
answer as "block" and an "allow" would skip its own allowlist; OpenCode's reply API differs between versions. So those
keep asking in their own UI and Pebble tells you they wait (with "Jump to terminal").

**Plan usage**: the Agents page's **Usage** tab lists every limit (Claude Code's 5-hour session, week and other weekly
limits; Codex's; DeepSeek Harness's tokens) with when each resets. For Claude, Pebble asks Anthropic every 5 minutes
with the sign-in Claude Code keeps on this PC (`~/.claude/.credentials.json`), so it works for the Claude app's
sessions too; when that sign-in has expired, Pebble renews it the way Claude Code does and writes the new tokens back
into the same file (the tokens go only to Anthropic). At 75%, 90% and when a limit is reached, a notification and a
peek on the island say so, and Pip looks worried for a moment (Settings → General → Notifications).

**DeepSeek** (and other providers): when Claude Code or OpenCode runs on a DeepSeek model, the island says so
("Claude Code · DeepSeek · deepseek-chat"), read from the model name.

**Jump to terminal** brings the agent's window forward. In VS Code and Cursor, the [Pebble extension](extensions/vscode)
also shows the exact terminal tab.

**Terminals**: Settings → Agents → *Terminals* adds a few lines to Windows PowerShell,
PowerShell 7 or Git Bash (between `# >>> pebble >>>` markers; untick to remove). Commands that ran at least
`terminals.minSeconds` (10) tell you when they finish, red when they failed.

| From the island (Claude Code) | How it reaches Claude |
| --- | --- |
| Allow / Always allow / Deny | `PermissionRequest` hook, held open until you answer. The terminal prompt stays usable; the first answer wins |
| Answer a question (pick options or type your own) | the same hook for `AskUserQuestion`, with your answers in `updatedInput.answers` |
| Approve a plan, or send it back with feedback | the same hook for `ExitPlanMode` (allow, or deny with your feedback) |
| Reply after it stopped | `pebble-native hook reply`, an `asyncRewake` Stop hook: your text wakes Claude (exit 2) |
| Usage ring, context, model | the status line (`curl.exe` to Pebble). Your own status line is never replaced; then there is no ring |

Every file Pebble writes to gets a backup once (`*.pebble-backup`); your own entries are never touched, and a file
that is not valid JSON is never written.

## Pip

![Pip in every mood and outfit](docs/screens/pip-gallery.png)

Pip lives in the island. He glows in the colour of what your agent does, and he reacts:

| Mood | When |
| --- | --- |
| focused / asks you / sad | an agent works / needs you / stopped with an error |
| worried | a CLI just passed 75%, 90% or 100% of its session or weekly limit |
| happy (+ confetti after long tasks) | a task just finished |
| love (+ hearts) | you answered or replied from the island |
| curious, eyes follow your mouse | you point at the island (Settings → Pip → Eyes follow my mouse) |
| dancing | music plays on this PC |
| sleepy | no mouse or keyboard for 10 minutes (`pip.sleepAfterMinutes`) |
| grumpy, then dizzy | you poke him (click right on him) 3, then 6 times |

He blinks and winks now and then, and chirps (no words; off with `features.sound`). Finished tasks earn outfits
(glasses 10, cap 25, headphones 50, crown 100) and achievements; seasonal hats come by themselves (`pip.outfit: "auto"`).
Settings → **Pip** picks an outfit. **Your own outfits**: drop an SVG into `%APPDATA%\Pebble\outfits` (it sits on his
head) and pick it in the same menu. **Pip's look** (same page) sets his colours: the theme's (`pipBody`, `pipVisor`),
lavender, cream or graphite like the app icons, or your own body and visor colours. He is a glass pearl ([pearl.ts](app/renderer/island/pearl.ts)); **Shape** brings back
the robot he was until 0.8 ([pip.ts](app/renderer/island/pip.ts)). While `npm run dev` runs, http://localhost:5173/pip-gallery/index.html shows every
mood live as you edit. Settings → Advanced → Test mode → **Pip: …** plays each mood in the island.

**Chat with Pip** (the Pip page): out of the box he answers with a **free AI** (Pollinations, an open model, no account or key; your messages go to pollinations.ai). Settings → **Pip's chat** picks someone else: Claude Code or Codex (your own plan, run
in an empty folder with Pebble's hooks off), or the Anthropic, OpenAI, Gemini or DeepSeek API with your key (kept
encrypted in `%APPDATA%\Pebble\keys.secrets`, sent only to that provider). The conversation stays in memory only. The model is picked from the
provider's own list. The `claude` and `codex` commands need their own sign-in (the Claude desktop app's does not count):
when they are not signed in, the chat offers **Sign in**.

**Pip can do things**: ask him for a timer, a task with a time, a note, focus, or the music and the volume. What he did
shows under his answer, with **Undo** for what he added; before he finishes a task or stops a timer or focus he asks, and
no answer means no. Works with Claude Code and the Anthropic API for now (*Pip can do things* in Settings → Pip's chat).

![What Pip did, with Undo, and a card that asks first](docs/screens/pip-acts.png)

**Screen buddy**: point at a window and press **Ctrl+Alt+B**, or press the eye on the Chat page and pick one. Pip gets
its picture and the text Windows' OCR reads on it, with your next message (DeepSeek, which cannot see pictures, gets the
text only). The screenshots are deleted with Clear. **Voice**: **Ctrl+Alt+Space** (or the mic) opens the chat and starts
Windows voice typing, and what you said is sent 2 seconds after you stop talking (*Send when I stop talking* turns that off); the speaker on an answer reads it aloud, or switch on *Read answers aloud*. Pip reads each answer in its own language, with Windows' voices, or, if you choose **Natural** in Settings → Pip's chat → Voice, with natural voices that run on this PC ([Piper](https://github.com/rhasspy/piper), MIT, 50+ languages). They are an optional download: choosing them fetches the engine once from GitHub (22 MB, checked), and each language's voice comes from Hugging Face ([rhasspy/piper-voices](https://huggingface.co/rhasspy/piper-voices), about 60 MB, each voice under its own licence) the first time an answer in it is read; nothing you read is sent anywhere. Shortcuts are in
Settings → General.

**Chat apps** (experimental, Settings → Pip's chat → Chat apps): claude.ai, ChatGPT, Gemini and DeepSeek in Chrome or Edge show up on
the Agents page through Pebble's extension ([extensions/chat](extensions/chat), load it unpacked and paste the pairing
key): you see when an answer is done or asks you something, and can reply from the island. The Claude and ChatGPT
desktop apps can be followed too (beta, UI Automation). A reply is typed only into an empty message box, and never
sent twice by itself.

> **Warning:** They read those sites in your own browser and type for you, which the terms of OpenAI, Anthropic and others forbid for their chat apps (automated access): using them may put your chat account at risk. They are off until you set them up.

## Extras

| Usage forecast | Your week | Cards with buttons |
| --- | --- | --- |
| ![](docs/screens/page-usage.png) | ![](docs/screens/page-week.png) | ![](docs/screens/page-actions.png) |

| Home | Music | Files |
| --- | --- | --- |
| ![](docs/screens/page-home.png) | ![](docs/screens/page-music.png) | ![](docs/screens/page-files.png) |

The open island has its page tabs on top: **Home, Agents, Pip, Music, Files, Clipboard, Notes, Focus, Widgets** (arrow keys too; Settings → Island → Pages leaves out the ones you don't use).

| Page | What it does |
| --- | --- |
| Home | A big clock, picture tiles (weather, music, agents, focus; the weather opens the forecast for your city on MSN Weather), your day on one line (meetings, tasks, the next prayer), Wi-Fi and Bluetooth switches (right-click: Windows' own lists), connectors and batteries as chips, **today with your agents** (tasks done, time worked, files changed, how much of each CLI's week went today; kept in `%APPDATA%\Pebble\today.json`), one line with the next prayer, your top app today and glasses of water, today's to-dos, and quick controls (volume, mute, microphone, power mode, CPU and memory) |
| Music | Whatever plays on this PC (Spotify, a browser, any player) from Windows' media controls: a large cover that colours the page, a wavy seekable progress bar, controls, volume, **Player \| Lyrics** (timed lyrics from LRCLIB). **Apps**: each app's own volume and mute, like Windows' volume mixer. The island shows the cover, the line being sung and a real sound wave; an agent then moves to the split pill |
| Files | Drop files on the island to keep them on a shelf; drag them out into any app. **Snip**: Windows' snipping overlay; the snip lands on the shelf (Pictures\Pebble) and the text OCR reads on it goes to the clipboard list. **Phone**: a QR code for your phone's camera (same Wi-Fi): save what is on the shelf, or "Send to PC" into Downloads |
| Clipboard | Your last 25 copied texts and pictures, in memory only (never on disk); pin the ones to keep; copies marked private by password managers are skipped, and keys show only their ends |
| Notes | **Notes**: saved as you type (`%APPDATA%\Pebble\notes.json`). **To-do**: tasks, with a time for a reminder on the island (Done / In 10 min) and Windows, and daily repeats |
| Focus | A timer of 60 marks that go out one by one, and a stone per finished round; the island shows it as a ring around Pip and chimes at the end. Focus sounds (rain, deep, waves) while it runs |

**Focus guard** (Settings → Extras, off by default): while a focus timer runs, when you open a site or app from `focusGuard.sites` (a word in a browser tab's title, or a program
name), a calm screen asks you to breathe once, then: go back (the window is
minimised) or open it anyway (left alone for `focusGuard.snoozeMinutes`).

**Resting island chips** (Settings → Island): time, battery, CPU, memory or the next prayer left and right of Pip.

**Reminders** (Settings → Reminders, off until you switch them on): drink water and stand up, every so many minutes
within the hours you choose; time away from the PC counts as a break. **Prayer times** are worked out on this PC
(adhan) from your city: the next one on Home and as a chip, a reminder at each, and music can pause. Your city is asked
once (Settings → Reminders) and the Weather connector uses it too when its own city is blank.

**Screen time** (Settings → Extras, on): how long each app is in front today, counted on this PC only and only while
you are there; the top app shows on Home (`%APPDATA%\Pebble\screentime.json`, today only).

**Usage forecast** (Agents → Usage): each plan limit shows where it is heading at the pace since its window started
("at this pace, full at 16:10"), and Pebble tells you when a limit that was at 90% or more starts over.

**Your week** (Agents → History): tasks, time and cost of the last seven days, per agent (`%APPDATA%\Pebble\today.json`).
Cost comes from Claude Code's status line: its own estimate at list prices, not your bill.

**Stay awake** (the cup on the Agents page, off until you switch it on): the PC does not go to sleep while an agent works,
only when plugged in; the screen may still turn off.

**Disk space**: when the Windows drive gets almost full (under 8% or 5 GB free), a peek and a notification, at most once a day.

**Calendar Join**: two minutes before an online meeting from your calendar connector (Teams, Zoom, Meet, Webex), the
island shows its Join button until ten minutes in.

**Peeks**: short notices on the island when something changes: sound device, Caps Lock, keyboard language,
microphone, charger, usage (Settings → General → Notifications).

Privacy: lyrics lookups send only the song's title, artist, album and length to lrclib.net; finding your city sends
only its name to Open-Meteo. The phone drop runs only while its page is open (at most an hour), on your own Wi-Fi or
cable address, behind a random key in the QR code, and marks files it receives as from the internet; Windows asks once
whether Pebble may accept connections there. Nothing else leaves the PC.

## Connectors

![Widgets](docs/screens/page-widgets.png)

Connectors bring other apps and web services into the island: a chip next to Pip, cards on Home and the **Widgets**
page, a live activity in the small island (a match, a call, an upload) and notifications. Settings → **Connectors** turns
them on; **Settings and keys (connectors.json)** is where you fill in what they need. A token or private link you type
there moves into encrypted storage (Windows DPAPI) when you save, and the file then says `(saved encrypted)`.

| Connector | Needs | Shows |
| --- | --- | --- |
| GitHub | a token | reviews waiting for you, unread notifications, and your open PRs' CI: live in the island while it runs (checks done of all, a look every 30 s), then passed or failed. **Approve**, **Merge** (the commit the card shows) and **Run again** (failed checks) sit on each line; they need a token with write access to pull requests, contents and actions |
| Local servers | – | which of your dev servers answer on this PC (3000, 5173, 8080, 4200, 8000 or your own ports) as a chip and a card to open or **stop** each one, a notification when one stops (nothing leaves the PC) |
| Weather | your city | temperature chip (Open-Meteo, no account), rain in the next hour |
| Live scores | your team (+ league) | your match live in the island, a notification per goal (ESPN's unofficial scoreboard endpoint: not a documented or licensed API, so it may stop working) |
| Calendar | your calendar's secret iCal link | the next event, a reminder a few minutes before |
| News feeds | RSS/Atom addresses | the newest items, a notification for new ones |
| Watch a value | an address, then **Find values** and pick one from the list | the value, a notification when it changes, or only when it goes above or below limits you set (a price alert) |
| Countdowns | your dates, one per line (`Eid: 2027-03-10`) | the nearest as a chip, all of them on a card, a notification when one arrives (nothing leaves the PC) |
| Webhook inbox | – | anything that POSTs `{"title","text","progress"}` to its local address (Settings → Connectors → *Copy its webhook address*) |
| DeepSeek balance | your API key | your balance, a warning when it runs low |
| Windows apps | – | a meeting in Teams or Zoom, OBS recording… (window titles, nothing leaves the PC) |

**Write your own** in a few lines: [docs/PLUGINS.md](docs/PLUGINS.md) (the example there is
[examples/plugins/hacker-news](examples/plugins/hacker-news), and the tests run it as written). A connector runs with
only the Pebble API (no files, no other network than the hosts it declares): the built-in ones share one process, and
each one you add gets its own. Pebble asks before running one you added, and again when its permissions change.

## From scripts: the `pebble` CLI

Put the [cli](cli) folder on your PATH, then from cmd, PowerShell or Git Bash:

```
pebble notify "Build done" --title CI             # a message in the island + a Windows notification
pebble notify "Tests failed" --kind error
pebble ask "Deploy to production?" --options Yes,No  # waits; prints your answer (exit 1 if unanswered, 2 if Pebble is off)
```

## The native helper

`pebble-native.exe` ([native/](native), C#, NativeAOT, ~9 MB, no .NET install needed) does what Electron cannot:

| Mode | Used for |
| --- | --- |
| `serve` | Pebble's helper (JSON lines over stdio): the window in front (game mode), focusing a window (jump to terminal), the window under a point and screen capture (screen buddy), now playing + controls + album art, volume and the live sound level, Wi-Fi/Bluetooth switches, Windows voices, voice typing |
| `hook window` / `hook reply` | Claude Code's hooks for jump-to-terminal and replies (milliseconds; the PowerShell versions took seconds) |
| `hook relay` | Gemini CLI's and Cursor's hooks: passes each event to Pebble and always answers what the agent expects |
| `mcp` | an MCP server with `notify` and `ask_user`, for any agent that speaks MCP |
| `cli` | the `pebble` command |
| `selftest` | checks every capability without changing anything and prints a JSON report |

If the exe is missing, Pebble still runs; game mode and jump to terminal are off and the log says why.

## Using the island

| Do | What happens |
| --- | --- |
| Point at it (or click, with "Open when I point at it" off) | Opens the Agents page; it closes when the mouse leaves (not while you type) |
| Right-click it, or **Ctrl+Alt+H** | Tucks it into a thin coloured line (dashed: stopped, dotted: needs you); clicks pass through, and every service rests (below). Point at the line to bring it back |
| A question during a full-screen game | Only the thin line shows; point at it to answer, and it is gone again after |
| **Ctrl+Alt+K** | Opens **Pip's page**: one box for everything, in plain words, in any of its languages. Instant answers show above it as you type, and Enter takes them: a sum (`what's 15% of 80`), a conversion (`how many miles is 5 km`, `how much is 100 dollars in euros`), the time somewhere (`what time is it in Tokyo`), a translation (`translate good morning to French`, with Pip's chat provider), a timer (`set a timer for 10 minutes for tea`: the island counts it down; `timers` lists and stops them), a colour (`#53e4ff`, `rgb(…)`; `pick` reads the colour under the mouse), or a tool on what you copied (`format the json`, `base64`, `camel`, `sha256`, `count`…; `explain this` and `summarize this` send it to Pip). Anything else is a message to Pip; Tab asks Pip even when there is an instant answer. Settings → Pip's chat → Instant answers: the language translations go into, the clipboard tools, explain and summarize |
| **Ctrl+Alt+P** | Opens or closes it, with the keyboard in it: Tab and Enter answer a question, arrows go between pages, **Esc** closes it and gives the keyboard back |
| An agent needs you | It grows into a card (Allow/Deny, or the answer buttons), even when tucked, plus a Windows notification |
| Something runs full screen on its screen | It hides (game mode) and comes back after |

"Done" stays on the island until you have looked at it, then fades. The clock icon on the Agents page shows the last
40 finished turns (kept in `%APPDATA%\Pebble\history.json`; Settings → Advanced → Clear history).

Settings → **Island** switches notch/floating, hover/click, where along the top (left, middle, right), detailed or minimal, game mode, screen, and which pages show. **Game strip** (Settings → Game strip, **Ctrl+Alt+G**): over a full-screen game or video, a slim line instead of the island, with what you pick, in your order: the time, CPU and memory use, GPU use and temperature (as Task Manager reads them), CPU temperature (only on PCs that report it), your agents, the song playing. Frames per second are not shown: Windows lets only administrators trace them. Pointing at a reminder, a notice or a meeting's Join leaves it in place, so its buttons are easy to hit. Settings has a search (Ctrl+F); Windows notifications switch on or off by source (Settings → General). Settings → Appearance → **Motion** follows Windows'
animation setting, or forces full/reduced. Settings → Advanced → **Test mode** plays every state without a real session; from a
terminal, `electron . --scene=plan` does the same (`--scene=off` to stop) and `electron . --quit` quits Pebble.

## Always on, kept light

Pebble runs all day, so it does as little as it can. At rest the island draws no frames; when something moves it
draws at most 60 a second. Built-in connectors share one process. While an agent works (the light runs round the edge) it uses about 14% of one CPU
core. Music on the resting island takes 7–9% (about 17% with timed lyrics), and the open Music page about 24%.

**Rest** (Settings → General → *Rest when*): what nobody needs pauses, and connectors refresh once when Pebble wakes.

| When | What pauses |
| --- | --- |
| The island is tucked away (always) | everything: music, volume, sound wave, clipboard, PC readings, Wi-Fi/Bluetooth, connectors, screen time, file drops, desktop chat apps. Agents still reach Pebble; a question brings the island back |
| You are away (as long as Pip takes to fall asleep), or a game runs full screen (with game mode on) | the same, except music (a game still counts as screen time). Coming back wakes everything within a few seconds |
| On battery | connectors and PC readings |

## Make it yours

Everything lives in `%APPDATA%\Pebble` and applies the moment you save:

| File | What |
| --- | --- |
| `settings.json` | Only what differs from the defaults in [app/shared/settings.ts](app/shared/settings.ts). A broken edit is logged and ignored |
| `themes/*.json` | Your themes. `custom.json` starts as a copy of the default; select it with `"theme": "custom"` or from Settings → Appearance, where **Customize colours** edits it with a live preview (a change starts from the theme in use). `"theme": "auto"` follows Windows: Default when dark, Mist when light |
| `logs/pebble.log` | The log (tokens and keys are masked) |

Theme tokens become CSS variables (`fontSize` → `--font-size`; numbers are px). Built-in themes are in [themes/](themes).

**First start** shows a short welcome tour (language, which AIs, terminals, then you try opening, closing and tucking
away the real island, with a small demo and a tick for each; then the theme, reminders, screen time and prayer times;
Pip's name at the end). **After an update**, Settings opens on **What's new** with the release notes; every earlier
release is there too, any time. Tips appear once, in the moment
they help (the first question, the first open island, the first file on the shelf). Settings → General shows the tour
again, or `Pebble --welcome`. **Languages**: English, Arabic, Spanish, French, German, Brazilian Portuguese, Turkish, Russian and Simplified Chinese
(a new install starts in Windows' own), everywhere: the island, Settings, the tour, the tray
and notifications (Arabic lays Settings, the tour and the open island's pages out right to left). The words are in [i18n/](i18n); a language
is its file there plus a line in [app/shared/i18n.ts](app/shared/i18n.ts), and a missing word falls back to English.

**App icon** (Settings → Appearance): Pip as a lavender, cream or graphite pebble, for the tray and Pebble's
windows. The installer and its shortcut keep lavender, since Windows reads that one from the exe file itself.

**Living skins** (Settings → Island): the island glows hot with embers while the processor works hard, frosts over
when the PC idles, grows a spider web at night (23:00–05:00) and vines after a long day (8+ hours since its first start
today). At rest the island draws no frames, so a skin holds still until something moves.

**Fix in Word**: show Pip a Word window (the eye, or Ctrl+Alt+B), then **Fix in Word**. He reads the open document,
proposes fixes, and the ones you tick go in as tracked changes, so you accept or reject each in Word (Review).

**Diagnostics** (Settings → Advanced): checks the agent server, every native helper capability (with OCR and UI
Automation), each agent, connector, the chat's provider and the browser extension, with a report you can copy.

**Remove Pebble from all agents and shells** (Settings → Advanced): takes Pebble's hooks out of every agent and terminal
and keeps them off. Uninstalling from GitHub's installer does it for you; do it yourself before removing the Microsoft
Store version.

## If an antivirus flags Pebble

Pebble is not code-signed yet, and its helper does things security tools watch for in unknown apps: it reads other
apps' windows, watches the mouse and the window in front, and adds hooks to your coding agents' settings. Some
antivirus programs (or an AI agent asked to investigate) can mistake that for malware and quarantine or delete it. The
source is all here; each release is built by GitHub Actions from it.

**If Pebble was removed without its uninstaller**, its hooks stay in your agents' settings. Pebble's Claude Code hooks
and its PowerShell prompt line check that Pebble is still there and quietly do nothing when it is gone (from 0.4.1 on).
To take them out completely, either reinstall Pebble and uninstall it from Windows Settings, or remove the entries that
mention `X-Pebble-Token` or `pebble-native` from `~/.claude/settings.json` (and the other agents' files listed under
[Agents](#agents)). Your own status line is kept inside Pebble's, base64-encoded after `--then-b64`: decode it to get
it back.

## Code signing policy

Free code signing provided by [SignPath.io](https://signpath.io), certificate by [SignPath Foundation](https://signpath.org)
(applied for; until it is approved, releases are not code-signed).

- Committers and reviewers: [Yousef Ghanem](https://github.com/YousefYGhanem)
- Approvers: [Yousef Ghanem](https://github.com/YousefYGhanem)

Every release is built by GitHub Actions from the source in this repository, and each signing request is approved by
hand. Privacy policy: see [Privacy](#privacy) and [PRIVACY.md](PRIVACY.md).

## Privacy

Pebble runs on your PC and has no server of its own: no account, no analytics, no tracking. It talks to the outside
only for features you switch on, and only to that feature's service: the AI provider you pick for the chat (with your
key or your own Claude Code / Codex login), LRCLIB for lyrics (title, artist, album, length), Open-Meteo for the
weather and to find your city, Frankfurter for the quick bar's exchange rates, ESPN for live scores, GitHub for its connector and for updates, Anthropic for Claude's
plan usage (with the sign-in Claude Code keeps on this PC). API keys and connector secrets are
encrypted for your Windows account. Clipboard history and the chat stay in memory; screenshots for the screen buddy
stay in `%APPDATA%\Pebble\chat` until you clear the chat.

## Trademarks

Pebble is an independent open-source project. It is not affiliated with, endorsed or sponsored by Anthropic, OpenAI,
Google, DeepSeek, Anysphere (Cursor), Microsoft, ESPN, GitHub or any other company whose products it works with. Claude,
Claude Code, ChatGPT, Codex, Gemini, DeepSeek, Cursor, Windows, Word and other names are trademarks of their owners and
are used only to say what Pebble works with.

## Code map

| Path | Role |
| --- | --- |
| `app/main/index.ts` | Startup, IPC handlers, notifications, settings → autostart and shortcuts, `--capture` |
| `app/main/store.ts`, `history.ts`, `today.ts` | settings.json + themes folder (validated, watched); finished turns; today's summary |
| `app/main/rest.ts`, `app/shared/today.ts` | When tools rest; usage alerts and the day's counts (pure) |
| `app/main/agents/hub.ts` | Local server (127.0.0.1, token): hooks, held decisions, reply waits, status line, CLI |
| `app/main/agents/registry.ts` | Every agent Pebble connects to (Settings and start-up use this list) |
| `app/main/agents/claude.ts`, `codex.ts`, `gemini.ts`, `cursor.ts`, `opencode.ts`, `aider.ts` | Add/remove Pebble in each agent's config |
| `app/main/agents/normalize.ts` | Gemini and Cursor events → the shared event shape |
| `app/main/agents/terminals.ts`, `config.ts` | Shell snippets; careful config/marked-block writing shared by all installers |
| `extensions/vscode/` | The VS Code / Cursor extension (terminal tab focus, long commands) |
| `app/main/native.ts` | Runs and talks to the native helper (requests, events, restarts) |
| `app/main/extras/` | Music + lyrics, shelf, clipboard, notes, focus timer, PC stats, radios (`index.ts`); phone drop (`drop.ts`); focus guard (`guard.ts`) |
| `app/renderer/island/*Page.svelte` | The pages: Home, Agents, Music, Files, Clipboard, Notes, Focus |
| `app/renderer/guard/` | The focus guard's calm screen |
| `app/main/connectors/` | The connector host (config, secrets, permissions, webhooks), the runner a connector process uses, and the shared process for built-ins (`shared.ts`) |
| `plugins/` | The built-in connectors (written with the same SDK as yours) |
| `docs/PLUGINS.md`, `examples/plugins/` | How to write a connector, and its example |
| `app/main/island.ts`, `tray.ts`, `log.ts` | Window (fixed, see-through, click-through), tray menu, logging |
| `app/main/settings-window.ts`, `app/renderer/settings/`, `app/renderer/welcome/` | The Settings window (tray → Settings…, the gear on Home, or `Pebble --settings`) and the welcome tour |
| `app/main/diagnostics.ts`, `app/main/ai/word.ts`, `app/renderer/island/skins.ts`, `i18n/` | Diagnostics, Fix in Word, living skins, languages |
| `app/main/ai/` | Pip's chat: the providers (the free AI, Claude Code, Codex, Anthropic, OpenAI, Gemini, DeepSeek) and the conversation |
| `app/main/chatapps.ts`, `app/shared/chatapps.ts`, `extensions/chat/` | Chat apps in the browser (extension) and desktop (UI Automation) as sessions |
| `native/Ocr.cs`, `native/Uia.cs`, `native/Input.cs` | Text on screen (OCR), reading and typing into desktop chat apps |
| `app/main/fullscreen.ts` | Game mode: whether the window in front covers the island's screen |
| `native/` | The native helper (C#): `Server.cs` protocol, `Windows.cs`, `Capture.cs`, `Audio.cs`, `Media.cs`, `Radios.cs` (+ speech), `Hooks.cs` (hooks + CLI), `Selftest.cs` |
| `app/shared/state.ts` | The session model: steps, diffs, questions, plans; the reducer every agent's events go through |
| `app/shared/` (other) | Settings schema, IPC contract, test scenes |
| `app/renderer/island/App.svelte` | The island: modes, frame loop, mouse, hello/goodbye, compact cards |
| `app/renderer/island/AgentsPage.svelte` | The open page: tabs, steps, diff, answer, reply, usage, history |
| `app/renderer/island/AskView.svelte`, `DiffView.svelte`, `md.ts` | Permission/question/plan UI, diff view, plan Markdown |
| `app/shared/pip.ts`, `app/main/pip.ts` | Pip's rules (moods, outfits, achievements); his stats and your own outfits |
| `app/renderer/island/pip.ts`, `particles.ts`, `sound.ts` | Drawing Pip and his outfits; confetti and hearts; chirps |
| `app/renderer/pip-gallery/` | A design page with every mood and outfit |
| `app/renderer/island/spring.ts`, `layout.ts`, `draw.ts` | Springs and jelly; modes and sizes; canvas outline, split pill, eyes |
| `cli/` | The `pebble` command (a .cmd that runs the native helper) |
| `tests/` | Reducer, store, installers, hub, native helper + hooks + CLI (Windows), springs and layout, full-screen rule |
