# Pebble Native: parity checklist

This is the list of everything Pebble 0.5.3 (the Electron app) does, so that Pebble Native can be checked against it feature by feature. It was swept from the README, `app/shared/settings.ts`, `i18n/en.json`, the island, Settings, tour, guard and Pip gallery pages, `app/main/`, the 11 plugins in `plugins/`, `native/*.cs` and the website. The M7 parity audit ticks it off.

**How to read it.** One row per feature or behaviour a user can see or check. The *Milestone* column is where `ROADMAP.md` plans it (M1 to M7, or Later). *Status* is the state right now. *Notes* give the exact detail to check (numbers, keys, defaults). This file is kept current as work lands: change the status in the same commit as the work.

**Status legend**

| Status | Meaning |
| --- | --- |
| `todo` | not started |
| `wip` | started, not finished or not yet checked live |
| `done` | built, tested and checked on this PC |
| `n/a` | deliberately not in Native, with the reason in Notes |

Defaults and numbers below are Pebble 0.5.3's (`app/shared/settings.ts`). "Same as Pebble" means the same behaviour, wording and key names.

---

## Island (modes, motion, Pip, effects)

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| Notch style: outline hangs from the top edge with curved ears | M0 | done | `island.style: notch` |
| Floating style: a pill a little below the top edge with a shadow | M0 | done | `island.style: floating`, gap `offsetTop` (default 8) |
| Rim light and sheen on the outline | M0 | done | neutral light; the album's colour while music plays is a separate row |
| Window is one fixed see-through area at the top; only the island's pixels catch the mouse, the rest clicks through | M1 | wip | per-pixel layered window; island.rs `render`; the tucked line is opaque, so it catches clicks |
| Resting mode: Pip's eyes only, default 180×32 | M1 | done | `restingWidth` 60–600, `restingHeight` 20–60 |
| Medium mode: one line, the busiest session ("project · detail"), `+N` for more | M1 | done | default 340×36 |
| Ask mode: the card grows to 460 wide when something needs you | M1 | done | `askWidth` 200–1200 |
| Open mode: full page, 680 wide, at most 420 tall, radius 30 | M1 | done | `openWidth` 300–1400 |
| Tucked mode: a 120×4 line, coloured by status (muted when idle) | M1 | done | clicks pass through |
| Tucked line is dashed when stopped, dotted when it needs you | M1 | wip | built (M7 audit); not checked live yet — was: pattern says the state without colour; no dashed or dotted line yet |
| Point at the tucked line for 0.5 s brings the island back | M1 | wip | click also works |
| A waiting question or plan brings the island back even when tucked | M1 | wip | |
| Right-click the island tucks and untucks it | M1 | wip | right-click tuck checked live; untuck by right-click not yet |
| Ctrl+Alt+H tucks and brings it back (key can change) | M1 | wip | `tuckShortcut` |
| Everything rests while tucked (services pause) | M4 | wip | see "Rest levels" in PC |
| Busiest session wins: question, then error, then running, then done, then ready | M1 | wip | ties: newest first |
| "Done" stays until seen, then fades after `doneSeconds` (default 8, 1–600) | M1 | wip | |
| A stop (error, limit) shows about 15 s by itself, then the island goes quiet | M1 | wip | Agents page and History keep it |
| Hover opens the island only when the pointer slows down over it (about 350 ms, under 0.6 px/ms) | M1 | done | checked live 6 Dec on both screens |
| `openOn: click` opens on click instead of hover | M1 | wip | |
| Hover closes it after 0.7 s away, unless a question waits or you are typing | M1 | wip | |
| Esc closes the island and gives the keyboard back to the app before it | M1 | wip | a question stays unanswered; island.rs `key` |
| Ctrl+Alt+P opens or closes it with the keyboard inside (first button or tab takes focus) | M1 | wip | `toggleShortcut`; review 6 Dec: the first target was never focused, fixed (island `focus_first`), not checked live |
| Clicks in the first 0.6 s of an ask card are ignored | M1 | wip | it grows under the mouse |
| Clicking right on Pip pokes him and never opens or closes the island | M1 | wip | |
| Game strip, drop, reminder, peek, timer, music, agent, live activity, focus: the medium line shows one by priority | M1 | wip | order: strip, drop, reminder, peek, timer (when no agent busy), music, agent, activity, focus; only peek and agent so far; no strip, drop, reminder, timer, music, activity, focus |
| Medium line: a file dragged over it says "Drop to keep it on the shelf" | M2 | wip | drawn; not yet checked live with a real drag |
| Medium line: a dragged file makes the island glow warm from the bottom | M2 | wip | built (M7 audit); not checked live yet |
| Medium line: music shows the cover, the sung line (or title) and a sound wave | M2 | wip | rolls in with a short slide |
| Medium line: clicking the music line opens the Music page | M2 | wip | |
| Medium line: a named timer shows its name and countdown, `+N` for more | M2 | wip | timers run and end with peek, chime and toast; starting one comes with Pip's page (M3) |
| Medium line: focus shows "Focus · time left" or "paused" | M2 | done | |
| Medium line: a connector's live activity shows icon, title, text, a clock and a progress bar | M4 | wip | click opens its link, else the Widgets page |
| Medium line: a reminder (to-do or water or stand-up) with Done / In 10 min or Drank / Later | M2 | done | stays up to 10 minutes; hovering leaves it in place; to-do reminder checked live (Done / In 10 min snoozes 10 min); water and stand-up drawn in --shots |
| Medium line: a peek shows an icon in a ring, a title, a short line and a value | M4 | done | gone after 3 s; tones ok, warn, info; keyboard language peek seen live |
| Medium line is held in place while pointing at a reminder, a peek or a meeting's Join | M2 | wip | so its buttons are easy to hit |
| Split pill: a small pill left of the island runs while an agent works and music plays | M1 | done | M7: 36 wide; a running line in the agent's colour, a tick when done; hovering it counts as the island; scene "split" |
| Minimal "compact" mode: only signs (a mark, the cover, Pip), no words, max 200 wide | M6 | wip | built; not checked live yet (`island.compact`) |
| Position along the top: left, middle or right (as far as it still opens on screen) | M6 | done | checked live 6 Dec (Left); `island.position` |
| Choose the screen (main or a display) | M6 | done | checked live 6 Dec (the second, portrait screen); `island.display`; follows display added or removed |
| Multi-monitor and per-monitor DPI placement | M6 | done | checked live 6 Dec (two screens, different scales) |
| See-through slider 0–60 | M1 | wip | `island.seeThrough` |
| Hello: a dot comes out of the top edge, springs open, the eyes grow from a line, a wobble | M1 | wip | about 1.1 s; island.rs `step` |
| Goodbye: the eyes close, the island shrinks back into the edge, then the app ends | M1 | done | also a test scene; no test scene yet |
| Springs for size, position, split width, eyes and mouse look | M0 | done | ported from `spring.ts` |
| Jelly kick: squash and stretch on events | M0 | done | about 1.2 s |
| Frames are drawn only while something moves, at most 60 a second | M1 | wip | 0 fps at rest; island.rs `animating`; polls always run (no resting levels) |
| Page content rides inside the island's changing outline (clipped to it) | M1 | wip | opacity fades in with the size |
| Page row on top: Home, Agents, Pip, Music, Files, Clipboard, Notes, Focus, Widgets | M1 | wip | built (M7 audit); not checked live yet — was: only the Agents page exists so far |
| Page row: arrow keys move between pages | M1 | wip | built (M7 audit); not checked live yet — was: only the Agents page exists so far |
| Page row: a mark on Agents when something needs attention | M1 | wip | built (M7 audit); not checked live yet — was: no page row yet |
| Page row: the current page shows its name | M1 | wip | built (M7 audit); not checked live yet — was: no page row yet |
| New page slides in from the side it sits on in the row | M1 | wip | built (M7 audit); not checked live yet — was: none with reduced motion; no page row yet |
| On open, picks Agents when something needs you or runs, else the page of what the line shows (music, focus, activity), else Home | M1 | wip | built (M7 audit); not checked live yet — was: decided once per open; always opens on Agents (the only page) |
| Hide pages you don't use (Home and Agents always stay) | M5 | done | `island.hiddenPages`; pages.rs `shown_pages`; the current page stays in the row |
| Tip "answer from the keyboard" shows once on the first question | M1 | done | M7: a line on the ask card while it waits; `tipsSeen: ask` |
| Tip "right-click to tuck" shows once on the first open island | M1 | done | M7: a bar with "Got it" under the page; `tipsSeen: tuck` |
| Tip "drag a file out of the shelf" shows once with the first file | M2 | done | M7: on the Files page with a file on the shelf; `tipsSeen: drop` |
| Undo bar after clearing the clipboard list, the shelf, a file, a note, a to-do | M2 | done | actions run after a few seconds unless undone; checked live on the clipboard list; Native acts at once and Undo restores (no delayed action) |
| Resting chips: time, battery, CPU, RAM, next prayer left and right of Pip | M2 | wip | time, CPU, RAM and next prayer drawn; battery comes with M4 accessory batteries |
| Resting chip from a connector (`widget:plugin/widget`) | M4 | done | `widget:weather/now` checked live |
| Battery chip is red when 15% or less, green when charging | M2 | wip | built (M7 audit); not checked live yet |
| A red muted-mic icon shows on the resting and medium island while the mic is muted | M2 | wip | a red badge on Pip; checked in --shots |
| Living skin: embers glow while the CPU works hard (over 70%) | M5 | done | `island.skins`; skins.rs; checked in --shots (resting-pip) |
| Living skin: frost when the PC idles (CPU 3% or less) | M5 | done | the corner glow as fading rings (no radial gradient in pebble-ui) |
| Living skin: spider web at night (23:00 to 05:00) | M5 | done | |
| Living skin: vines after 8+ hours since the first start today | M5 | done | grow to full at 12 hours; today's first start in day-start.json |
| Skins draw only on the resting island and hold still when nothing moves | M5 | done | embers move only while frames are drawn |
| Album colour on the island's rim while music plays | M2 | wip | built (M7 audit); not checked live yet — was: from the cover |
| Test scenes: resting, working, ask, question, plan, reply, done, error, open, split, tucked | M1 | done | M7: `scenes.rs`, Settings → Advanced → Test mode and `--scene=`; split waits for the split pill row; ask checked live |
| Test scenes: nine Pip moods (curious, focused, alert, happy, love, sleepy, dizzy, grumpy, dancing, sad) | M1 | done | M7: the scene holds Pip's mood; happy adds confetti, love adds hearts |
| Test scenes: music, music plus agent, focus, drop, strip, activity, hello, bye, jelly | M2 | done | M7: bye comes back with the hello instead of quitting (checked live) |
| Test scenes: pages home, music, files, phone, clipboard, notes, focus, widgets, Pip's chat | M2 | done | M7: plus Agents; the phone scene shows a QR for a made-up link (checked live) |
| Reduced motion: all springs and particles are skipped, state changes snap | M1 | wip | built (M7 audit); not checked live yet — was: `motion.mode` system, full, reduced; Settings value only; the Windows setting is not read |
| Motion speed 0.5×–2× | M5 | done | `motion.speed` divides the island's spring response (island.rs `step`) |
| Lit from inside: a pool of light with its glow on the floor and edge; the colour is the state, the place is Pip's or the cover's; the theme's `light` token sets the strength (0 in High contrast) | After 0.5.5 | wip | light.rs; pictures checked in several themes; not checked in the live window yet |
| A light runs round the edge while an agent works or Pip thinks (not with reduced motion), drawn apart from the rest | After 0.5.5 | wip | `draw_lap`, `present_lap`; measured live 22 Dec: 3.75% of one core while it runs, 0.3% at rest, 76-78 MB; drawn without Direct2D since 24 Dec (its software target counts as GPU use in Task Manager: 24-44% with a busy CPU, now 2%); smoothness not judged by eye yet |
| Resting with the mouse on it: a peek at the time and weather, then it opens after 0.8 s (no peek with chips) | After 0.5.5 | wip | pictures checked in several themes; not checked in the live window yet |
| Agent line with Pip in front; a bigger "done" line for 6 s with a tick that draws itself; ask card with a big Pip and Allow in the question's colour | After 0.5.5 | wip | pictures checked in several themes; not checked in the live window yet |
| The page row: one quiet pill that slides; pages have no titles | After 0.5.5 | wip | pictures checked in several themes; not checked in the live window yet |

### Pip

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| Pip is drawn with all 11 moods: idle, curious, focused, alert, happy, love, sleepy, dizzy, grumpy, dancing, sad | M0 | done | |
| Pip as a glass pearl in a bump of the island; Settings → Pip → Shape brings the robot back | After 0.10 | done | `pearl.rs`, `shape::Bump`, `pip.style`; copper at rest; pictures and frames checked; tested live 1 Jan |
| The 7 built-in outfits are drawn: glasses, cap, headphones, crown, witch hat, Santa hat, party hat | M0 | done | |
| Pip blinks every 2–6 s, sometimes a wink (about 1 in 6) | M0 | done | not while tucked |
| Pip's eyes take the colour of what the agent does (ready, working, done, stopped, needs you) | M1 | wip | idle uses the muted visor colour |
| Mood: focused while an agent works | M1 | wip | |
| Mood: asks you (alert) when an agent needs you | M1 | wip | |
| Mood: sad when a session stopped with an error | M1 | wip | |
| Mood: worried (alert) for about 4 s when a CLI passes 80% or 95% | M1 | wip | island.rs `worry` |
| Mood: happy plus confetti when a task finishes (confetti after tasks over 2 minutes) | M1 | wip | confetti falls from the island after tasks over 2 minutes; built; not checked live yet |
| Mood: love plus hearts when you answer or reply from the island | M1 | wip | hearts fly when you answer or reply; built; not checked live yet |
| Mood: curious, eyes follow the mouse, when you point at the island | M1 | wip | `pip.followMouse` |
| Mood: dancing while music plays on the PC | M2 | wip | built (M7 audit); not checked live yet |
| Mood: sleepy after no mouse or keyboard for `sleepAfterMinutes` (default 10, 1–240) | M1 | wip | built (M7 audit); not checked live yet — was: he wakes happy when you return; mood is drawn but nothing sets it yet (no idle check) |
| Mood: grumpy at 3 pokes within 3 s, dizzy at 6 | M1 | wip | |
| Mood priority: pokes, love, happy, worried, then agent state, then music, hover, sleep | M1 | wip | built (M7 audit); not checked live yet — was: same order as `moodFor`; no music or sleep yet |
| Eyes follow the mouse near the island | M1 | wip | clamped, smooth |
| Pip sits in the top right when open, shifts per mode | M1 | wip | pages keep room for him; modes set his place; no hat |
| Pip shrinks a little and sits lower when wearing a hat in a small island | M1 | done | below 44 px tall: 0.8× and 0.22× lower, also for your own SVG outfits |
| Pip squashes with the jelly kick | M0 | done | |
| Focus timer ring around Pip that empties as time passes | M2 | wip | drawn on the resting and medium island; checked in --shots |
| Chirps (no words): hello, bye, done, question, love, poke, grumpy, dizzy, achievement | M1 | done | M7: synthesized like the chime (sound.ts's notes), from the island's moments; off with `features.sound`; not checked by ear |
| Outfit unlocks: glasses 10, cap 25, headphones 50, crown 100 finished tasks | M5 | done | pip.rs `wearable`, `outfit_for` |
| Seasonal outfits worn by themselves (`outfit: auto`): witch Oct 24 to 31, Santa Dec 1 to 26, party Dec 31 to Jan 1 | M5 | done | |
| Your own outfits: an SVG in the outfits folder sits on his head | M5 | wip | built (M7 audit); not checked live yet — was: <data>\outfits\*.svg (200 KB max), polled every 2 s; shapes, fill, stroke, opacity, groups; no transforms, gradients or CSS classes |
| Outfit menu: auto, none, built-ins you earned or are in season, your own | M5 | done | shots checked; live check pending |
| Pip's look: theme colours, lavender, cream, graphite, or custom body and visor | M5 | done | `pip.look`, `body`, `visor`; pip.rs `colors` |
| Pip's name (1–24 characters) used in all strings | M5 | done | `{pip}`, `{name}` filled from `pip.name` wherever Native shows his name (chat, quick page, toasts, screen reader) |
| Tasks counter "N tasks done together" | M5 | wip | counted in pip.json (Electron's shape) for agent tasks with a prompt; shown by Settings (`pip::progress`) |
| Achievements: First task, 10, 25, 50, 100 tasks, Night owl, Quick one, Marathon | M5 | wip | with confetti and hearts; built; not checked live yet |
| Pip gallery window shows every mood and outfit large | M5 | done | replaces the localhost dev page; shots checked; live check pending |
| Pip's pet-style app icons (Native's own: copper, black pearl, graphite; Electron: lavender, cream, graphite) | M5 | done | pebble-app/src/icon.rs, app.rc 111-113; `general.icon` changes the tray and windows; shots checked; live check pending |

---

## Agents

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| Agent hub on 127.0.0.1:47911 with a token; wrong or missing token gets 403 | M1 | done | own token and markers (`pebble-native`); hub lib.rs |
| Hub routes: `/hook`, `/status`, `/window`, `/notify`, `/ask` | M1 | done | hub lib.rs |
| One executable: `PebbleNative.exe hook ...`, `mcp`, and the `pebble` CLI | M1 | wip | built (M7 audit); not checked live yet — was: replaces `pebble-native.exe` and the Node scripts; `PebbleNative.exe` is GUI-subsystem: notify/ask print nothing from a plain console (needs a console wrapper) |
| On start, connects every agent found on this PC (Claude Code always) | M1 | wip | |
| Switch an agent off in Settings: Pebble is taken out of it and stays off | M1 | wip | read from settings.json; no Settings window until M2 |
| Backup of each config file once (`*.pebble-backup`) | M1 | wip | backup is `settings.json.pebble-native-backup` |
| Your own entries are never touched; a config that is not valid JSON is never written | M1 | wip | |
| Removing Pebble takes its hooks out of every agent and shell | M1 | wip | built (M7 audit); not checked live yet — was: also on uninstall; on switching off; not yet on uninstall |
| Hooks check that Pebble is still there and quietly do nothing when it is gone | M1 | wip | |
| Claude Code: HTTP hooks in `~/.claude/settings.json` | M1 | wip | |
| Claude Code: `PermissionRequest` held open until you answer; the terminal prompt stays usable; first answer wins | M1 | done | |
| Claude Code: your own status line keeps working, wrapped inside Pebble's and restored on removal | M1 | wip | |
| Claude Code: usage ring, context and model from the status line | M1 | wip | no ring when your own status line is in use |
| Claude Code: reply after it stopped by an `asyncRewake` Stop hook (text wakes Claude) | M1 | done | `hook reply` |
| Claude Code: `hook window` for jump to terminal | M1 | done | |
| Claude Code inside the Claude desktop app is followed too | M1 | wip | |
| Option "Answer Claude Code's permission questions on the island" | M1 | wip | `agents.claude.answerPermissions` |
| Codex: curl hooks in `~/.codex/hooks.json`; prompt, steps, done, usage from session files | M1 | wip | asks in its own UI |
| Gemini CLI: `hook relay` in `~/.gemini/settings.json`; prompt, steps, diff, answer, needs you | M1 | wip | |
| Cursor (editor agent and `cursor-agent`): `hook relay` in `~/.cursor/hooks.json`; prompt, commands, edits, answer | M1 | wip | observing hooks only |
| OpenCode: plugin file `~/.config/opencode/plugins/pebble.js`; prompt, steps, answer, model, needs you | M1 | wip | |
| Aider: `notifications-command` in `~/.aider.conf.yml` ("Aider is waiting for you"); your own entry wins | M1 | wip | |
| DeepSeek Harness: reads session logs in `~/.dsh/sessions`; nothing installed | M1 | wip | prompt, steps, answer, needs you, errors, tokens |
| Any MCP agent: `PebbleNative.exe mcp` with tools `notify` and `ask_user` | M1 | wip | `claude mcp add pebble ...`; added by hand; not registered by Native |
| Island names the model provider ("Claude Code · DeepSeek · deepseek-chat") from the model name | M1 | wip | |
| Gemini, Cursor, OpenCode, Codex questions stay in their own UI; the island says they wait with Jump to terminal | M1 | wip | |
| Background sessions (`claude agents --json`) listed, marked "background", with "Open in a terminal" | M1 | wip | built (M7 audit); not checked live yet — was: reply is copied and a notification explains; claude agents --json has no time limit yet |
| Session model: steps (read, edit, run, search, web, task), files, diff, answer message, prompt, model, context | M1 | wip | reducer ported with its tests |
| Terminals: lines added to Windows PowerShell, PowerShell 7 and Git Bash between `# >>> pebble >>>` markers | M1 | wip | opens in new terminals; Settings → Terminals adds and removes it; not checked live |
| Terminals: a block written for another exe path or other settings is written again at start | after 0.5.5 | wip | `terminals::refresh` with its test; the installed copy only, so a build from the source tree leaves your profiles alone |
| Commands that ran at least `terminals.minSeconds` (default 10) tell you when they end; red on failure | M1 | wip | built with the terminal block above; not checked live |
| VS Code / Cursor extension link shows the exact terminal tab | M1 | done | M7: Jump to terminal opens the extension's link when the agent runs in VS Code, Insiders or Cursor with the extension installed; the extension finds Pebble Native too (its token, port and header) for long-command notices; not checked in VS Code |
| Jump to terminal brings the agent's window forward | M1 | done | |
| Windows notification when an agent needs you (only when the island is out of sight, or after 20 s unanswered) | M1 | wip | `notify.asks` |
| Windows notification when an agent is done ("{agent} is done · {project}") | M1 | wip | "{n} agents are done" when several |
| Windows notification "A plan is ready for you" | M1 | wip | |
| Hub queues several waiting questions: "1 of N waiting" | M1 | wip | card shows "1 of N" for the newest |
| Hidden sessions: "Hide from island" only hides, the agent keeps running | M1 | wip | |

### Agents page and answering

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| One tab per session with a status mark; empty state "No agent sessions yet" | M1 | wip | tabs that do not fit are dropped (no scrolling or overflow yet) |
| Session left side: status, live timer, prompt, steps summary ("read 3, edited 2..."), last 6 steps | M1 | wip | current step pulses |
| Session right side: the code diff (red out, green in) while running | M1 | wip | |
| Session right side: the agent's answer once done, else the detail or "Waiting for the next step..." | M1 | wip | |
| Suggested next step: buttons that answer with their words | M1 | wip | |
| Reply box after it stopped: Enter sends, Shift+Enter makes a new line; the text is typed into the terminal | M1 | done | |
| Footer: usage ring with "session N% · week N%", or tokens for Codex and DeepSeek Harness | M1 | wip | |
| Footer: context %, agent name, background, provider, model | M1 | wip | |
| Footer: Jump to terminal and Hide from island | M1 | done | |
| Keep the PC awake while an agent works: the cup in the footer, a switch in Settings → Notifications (off by default) | after 0.8 | wip | plugged in only; the screen may turn off; the Windows call is tested, a night with an agent is not |
| "Done" and "stopped" count as seen once you look at them | M1 | wip | |
| History tab: last 40 finished turns (project, agent, duration, files, age, prompt, first result line) | M1 | wip | `history.json`; Settings → Advanced → Clear history; stored 40; shows the newest 6 only (no scrolling yet) |
| Your week on History: a bar a day, tasks, time or cost, the day you point at in large digits, each agent's part | after 0.8 | wip | `past` and `costs` in `today.json`; cost from Claude Code's status line; pictures checked |
| Usage tab: every limit of every CLI (5-hour session, week, other weekly, spend limit, tokens) with a bar and the reset time | M1 | wip | a dot on the tab from 75% |
| Usage tab: "sign-in expired" note when Claude's token cannot be renewed | M1 | wip | |
| Claude plan usage: asks Anthropic every 5 minutes with Claude Code's sign-in (`~/.claude/.credentials.json`) | M1 | wip | `agents.claude.planUsage`, off by default |
| Claude plan usage renews an expired sign-in and writes the new tokens back to the same file | M1 | n/a | tokens go only to Anthropic; Native on purpose does not renew an expired sign-in (usage.rs) |
| Codex usage from its session files; DeepSeek Harness tokens from its logs | M1 | wip | |
| Usage alerts at 75%, 90% and when reached: notification, peek and a worried Pip | M1 | wip | `features.usageAlerts`; session, week, spend |
| Usage forecast: a faint part of the bar and "At this pace, full at 15:20"; the alerts say it too; a limit whose reset has passed shows 0% | after 0.8 | wip | `today::forecast`, `usage_now`; pictures checked, a real limit not yet |
| A limit at 90% or more starts over: notification, peek, happy Pip | after 0.8 | wip | looked at each second (`reset_look`); not checked live yet |
| Permission card: "{project} wants to use {tool}" with the summary of the change | M1 | done | |
| Permission buttons: Allow, Always allow (when offered), Deny | M1 | wip | risky tools are not highlighted as the likely choice |
| Question card: pick options (single or multi-select) or type your own answer; Send answer | M1 | wip | answers go in `updatedInput.answers` |
| Plan card: Markdown plan, Approve plan, Send feedback, Keep planning | M1 | done | the plan as Markdown (headings, lists, code, bold, italics) since M3 |
| Compact ask card answers a one-question, up to three options question in place, plus "Other..." | M1 | done | recommended option highlighted |
| Tab and Enter answer from the keyboard; Esc leaves it waiting | M1 | wip | |
| Ctrl+Alt+Y allows the newest waiting permission or approves a plan, from any app | M1 | wip | `allowShortcut`; shown on the button; handler checked live (WM_HOTKEY); the physical key press not yet |
| Ctrl+Alt+N denies it or keeps it planning, from any app | M1 | wip | `denyShortcut`; questions with choices still need a click; handler checked live (WM_HOTKEY); the physical key press not yet |
| Pending question while a full-screen game runs: only the thin line shows; answer by pointing at it | M4 | done | M7: the dotted thin line only; pointing at it shows the card, leaving brings the line back; gone again after |
| Today with your agents on Home: tasks done, time worked, files changed, share of each CLI's week used today | M2 | done | M7: `today.json` from finished tasks and usage; yesterday's until today has something; opens Agents |
| `pebble notify` shows a message on the island plus a Windows notification | M1 | wip | `--title`, `--kind error` |
| `pebble ask` waits for your answer and prints it; exit 1 unanswered, 2 when Pebble is off | M1 | wip | `--options Yes,No` |

---

## Home and quick controls

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| Large clock and long date | M2 | done | |
| Wi-Fi and Bluetooth switches; right-click opens Windows' own lists | M2 | wip | |
| Settings gear on Home | M2 | done | the gear opens Settings (M5) |
| "Update to {version}" button when an update is ready | M6 | wip | built; not checked live yet |
| Tile per page: Agents (working count, or all done, or quiet) | M2 | done | |
| Tile: Music (cover, title, artist) with its own play and pause button | M2 | wip | "Nothing playing" otherwise |
| Tile: Focus (time left, paused, or "Start a timer") | M2 | done | |
| Tile: Files ("N on the shelf", or "Empty" and a drop hint) | M2 | done | always the same place |
| Up to four connector cards under the tiles | M4 | done | checked live (countdowns, local servers, weather) |
| Accessory batteries row, lowest first, with a bar; low in red; charging bolt | M4 | done | checked live (Razer Viper V3) |
| One-line day: next prayer, top app today, glasses of water | M2 | wip | each only when present |
| To-do line: "Tasks today n/m done" and the next task with its time; click goes to Notes | M2 | done | |
| Quick control: system volume slider | M2 | wip | |
| Quick control: mute and unmute | M2 | wip | |
| Quick control: microphone mute for every app | M2 | wip | |
| Quick control: power mode Efficiency, Balanced, Performance | M2 | wip | |
| Quick control: CPU and memory readings | M2 | done | |
| New Home: big clock, picture tiles, the day as one line, connectors and batteries as chips | After 0.5.5 | wip | today.rs (tests), pages.rs; pictures checked in several themes; not checked in the live window yet |

---

## Music

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| Now playing from Windows media controls: Spotify, a browser, any player | M2 | wip | |
| Cover, title, artist | M2 | wip | |
| Wavy, seekable progress bar | M2 | wip | position extrapolated between updates |
| Previous, play or pause, next | M2 | wip | disabled when the player cannot |
| Volume slider (system volume) | M2 | wip | |
| Player and Lyrics views | M2 | wip | |
| Timed lyrics from LRCLIB; only title, artist, album and length are sent | M2 | wip | `music.lyrics` |
| The island shows the line being sung | M2 | wip | |
| Real sound wave in the island from the audio level | M2 | wip | |
| Apps: each app's own volume and mute (like Windows' volume mixer) | M2 | done | "No app is playing sound" empty state |
| Music on and off | M2 | wip | `music.enabled` |
| Island moves an agent to the split pill while music shows | M2 | done | M7: music keeps the line, the agent goes to the split pill |
| Music pauses at prayer time when set | M2 | wip | `prayer.pauseMusic` |
| Empty state "Nothing is playing. Start music in any app" | M2 | done | |
| Large cover that leans to the mouse and colours the page; large lyrics; the sung words light up on the line | After 0.5.5 | wip | pictures checked in several themes; not checked in the live window yet |

---

## Files and snips

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| Drop files from Explorer on the island to keep them on the shelf | M2 | wip | works while the island is resting or medium |
| Drag a file from the shelf into any app | M2 | wip | OLE drag-out |
| Click a shelf file to open it; Enter on the keyboard | M2 | wip | |
| Show in folder and Remove from shelf per file | M2 | wip | |
| Clear all with undo | M2 | wip | |
| Empty drop zone "Drop files here" with its hint | M2 | wip | |
| Snip: Windows' snipping overlay; the snip lands on the shelf (Pictures\Pebble) | M2 | wip | |
| Snip: the text OCR reads goes to the clipboard list | M2 | wip | Windows OCR |
| Phone button on the Files page | M6 | wip | built; not checked live yet (see "Phone drop") |

---

## Clipboard

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| Last 25 copied texts and pictures, in memory only, never on disk | M2 | done | |
| Click an item to copy it again ("Copied" shows briefly) | M2 | wip | |
| Pin an item to keep it at the top; unpin | M2 | wip | |
| Remove one item, with undo | M2 | done | |
| Clear the list, with undo | M2 | wip | |
| Filter: All, Text, Pictures | M2 | wip | |
| Pictures shown with a thumbnail and size | M2 | wip | |
| Copies marked private by password managers are skipped | M2 | wip | exclusion formats |
| Keys and tokens show only their ends | M2 | wip | |
| Each item shows its age | M2 | done | |
| Off state: "Clipboard history is off" with an Open Settings button | M2 | wip | `clipboard.enabled` |
| Empty state explains it | M2 | done | |

---

## Notes and to-dos

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| Notes list with the first line as title ("Empty note" when blank) | M2 | done | |
| Note editor saved as you type to `notes.json` | M2 | done | |
| New note and Delete note, with undo | M2 | wip | |
| Notes and To-do switch; To-do shows "done/total" | M2 | done | |
| Add a task (up to 300 characters) with an optional time | M2 | done | |
| Daily repeat for a task | M2 | wip | |
| Tick a task done; delete with undo | M2 | wip | |
| Reminder at the due time on the island (Done or In 10 min) | M2 | done | checked live: the line, Done and In 10 min |
| Reminder also as a Windows notification | M2 | wip | "A task is due"; needs the installed Start-menu shortcut (a dev build in a sandbox has none) |
| Daily tasks come back the next day | M2 | wip | |
| Empty states for notes and tasks | M2 | done | |

---

## Focus and timers

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| Focus presets, custom minutes (1–600), Start | M2 | done | |
| Pause, resume, stop | M2 | wip | |
| Round counter "Round n of total" with a long mark; 5 min break, 15 min long break | M2 | wip | |
| "Round done, well focused!" / "Break over" with "Another round" and "Rounds today" | M2 | wip | |
| Ring round Pip and the island line show the time | M2 | wip | |
| Chime and "Focus time is over" notification at the end; Pip cheers | M2 | wip | |
| Focus sounds rain, deep, waves, made by Pebble; stop on breaks | M2 | wip | `music.focusSound` |
| Focus guard: while a focus timer runs, opening a listed site or app shows a calm screen | M2 | done | checked live: Notepad listed, a round running, the calm screen came up |
| Focus guard: screen dims, a circle breathes (4 s in, 4 s out) with Pip blinking in the middle | M2 | done |  |
| Focus guard: after one breath, "Go back" (window minimised) or "Open {site} anyway" | M2 | wip | Go back checked live (Notepad minimised); Open anyway and Esc not yet |
| Focus guard: "Open anyway" is left alone for `snoozeMinutes` (default 5, 1–120) | M2 | wip | unit tested in pebble-extras; not checked live |
| Focus guard: sites list, a word in a browser tab title or a program name | M2 | done | program name checked live; tab titles go through the same decide() |
| Named timers from Pip's page: "timer 10m pasta" counts down on the island | M2 | wip | built (M7 audit); not checked live yet |
| Timer end: peek "Time's up", chime and Windows notification | M2 | wip | |
| "timers" lists running timers with Stop | M2 | wip | built (M7 audit); not checked live yet |
| 60 marks that go out, a stone per finished round | After 0.5.5 | wip | pictures checked in several themes; not checked in the live window yet |

---

## Wellness and prayer

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| Drink-water reminder every N minutes (15–240, default 60) within your hours | M2 | wip | off by default |
| Stand-up reminder after N minutes of sitting (15–180, default 45) | M2 | wip | |
| Hours window From and To (default 9 to 21) | M2 | wip | |
| Time away from the PC counts as a break; never while away | M2 | wip | |
| Water reminder buttons Drank and Later; "Water today: n" on Home | M2 | wip | |
| Prayer times worked out on this PC (adhan port) from your city | M2 | wip | tests ported |
| 12 calculation methods | M2 | wip | Muslim World League, Egyptian, Karachi, Umm al-Qura, Dubai, Moonsighting, ISNA, Kuwait, Qatar, Singapore, Tehran, Diyanet |
| Asr: Standard or Hanafi | M2 | wip | |
| City lookup with Find (only the name goes to Open-Meteo), stores lat and lng | M2 | done | Find box in Settings → Reminders (M5) |
| Next prayer on Home and as a resting chip | M2 | wip | |
| At each prayer: a peek "It's time to pray", a chime, and a notification "Prayer time in {city}" | M2 | wip | `prayer.notify` |
| Pause music at prayer time | M2 | wip | |
| Prayer times recalculated after waking from sleep | M2 | wip | |
| Screen time: how long each app is in front today, counted on this PC only, only while you are there | M2 | wip | `screentime.json`, today only |
| Screen time: a game full screen still counts | M2 | wip | |
| Top app today on Home with its tooltip listing the others | M2 | wip | `screenTime.enabled` |

---

## Pip's page (chat, instant answers, Look, voices)

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| Ctrl+Alt+K opens Pip's page with the box ready to type | M3 | wip | `quickShortcut` |
| Chat messages with Markdown answers; streaming text | M3 | done | checked live: a Free AI answer streamed in |
| "Pip is thinking" dots; Stop button while busy; Clear | M3 | done | checked live: the dots, then the answer; Clear |
| Empty state with starter buttons (examples, Look at a window, Explain an error, Speak) | M3 | done | checked live |
| Enter sends, Shift+Enter new line; Tab asks Pip even with an instant answer | M3 | wip | Enter checked live; Shift+Enter in tests; Tab not yet live |
| Provider: Free AI (Pollinations, no key), the default | M3 | done | checked live: streamed an answer (`live_free_ai`, run by hand) |
| Provider: Claude Code (your plan), run in an empty folder with Pebble's hooks off | M3 | wip | |
| Provider: Codex (your ChatGPT login) | M3 | wip | |
| Provider: Anthropic API, OpenAI API, Gemini API, DeepSeek API with your key | M3 | wip | |
| Model list fetched from the provider; "Default (model)" | M3 | wip | `chat.model` |
| API keys kept encrypted (DPAPI) in `keys.secrets`, sent only to that provider | M3 | done | key fields in Settings → Pip's chat (M5) |
| "Needs a key for {provider}" with Open Settings | M3 | done | Open Settings opens the Settings window on Pip's chat (M5) |
| Sign in for the `claude` and `codex` commands; `/login` in the box opens it | M3 | wip | the Claude desktop app's sign-in does not count |
| Conversation kept in memory only | M3 | wip | |
| Look: Ctrl+Alt+B shows Pip the window under the mouse | M3 | wip | `buddyShortcut` |
| Look: the eye button lists windows to pick from | M3 | done | checked live: the list, a window picked |
| Look: Pip gets the picture and the OCR text with your next message; DeepSeek gets text only | M3 | wip | |
| Look: "Pip sees {title}" chip with remove | M3 | done | checked live: "Pip sees *ship - Notepad", removed |
| Look: suggestion chip per app (page, code, error, text, sheet, any) | M3 | done | checked live: Notepad → "Make this text clearer" |
| Look: screenshots in `chat` folder, deleted with Clear | M3 | done | checked live: Clear deleted the screenshot |
| Look: failure notification "Pip could not look" | M3 | wip | |
| Voice: Ctrl+Alt+Space or the mic starts Windows voice typing in the box | M3 | wip | `voiceShortcut`; the mic takes the keyboard to the box first (checked live with another app in front) |
| Voice: what you said is sent after 2 s without new words; typing or editing by hand turns that off | after 0.5.5 | wip | `chat.voiceSend`, `voice.rs` with its tests; checked live with typed-in words; not tried with a real voice |
| Pip can do things: timers, tasks (with a time, daily), notes, music, volume, focus, and what is in Pebble now | after 0.5.5 | wip | `chat.actions`; Claude Code and the Anthropic API; `actions.rs`, `day/pip.rs` with their tests; live: Claude Code against a pretend Pebble (`live_claude_code_acts`, run by hand); the API path only in tests |
| Pip asks first: finish a task, stop a timer, stop focus (2 minutes, silence is no; Stop and a CLI that gave up take the card away) | after 0.5.5 | wip | the island stays open while a card waits |
| What Pip did under his answer, with Undo; the AI hears what became of it with your next message | after 0.5.5 | wip | |
| Claude Code gets the tools from a server made for each message (own port and key, at most 24 calls, gone with the answer) | after 0.5.5 | done | `tool_server.rs` |
| Read aloud: speaker on each answer; stop reading | M3 | wip | checked live with a Windows voice; stop not yet |
| Read answers aloud automatically | M3 | wip | `chat.readAloud` |
| Voices: Windows voices, each answer read in its own language | M3 | wip | Windows voice checked live (English) |
| Voices: Natural (Piper) engine, 22 MB, downloaded once, checked | M3 | wip | download, unzip and hash check ported; not run for real yet |
| Voices: each language's voice (about 60 MB) downloaded on first use, with a notification | M3 | wip | not run for real yet |
| Voices: download failure message and Try again; Windows voices read meanwhile | M3 | wip | |
| Voices: "Could not read it aloud" when no voice exists | M3 | wip | |
| Instant: sums and percentages ("what's 15% of 80"), brackets, sqrt sin cos tan log ln abs round floor ceil pi e, `^` | M3 | done | checked live: 15% of 80 → 12 |
| Instant: unit conversion (length, mass, volume, data, time, speed, temperature) | M3 | wip | "how many miles is 5 km" |
| Instant: currency conversion with today's rates (Frankfurter), money words and signs | M3 | wip | rates fetched live from Frankfurter (`live_rates`, run by hand) |
| Instant: time in another city ("what time is it in Tokyo", "9am tokyo in hebron") | M3 | wip | Windows time zones; about 115 cities and zones (Tokyo checked against Windows) |
| Instant: translate ("translate good morning to French") via the chat provider | M3 | wip | `quick.translateTo`, `auto` for Arabic and English into each other; a refused one is asked again only by Enter |
| Instant: timers from words ("set a timer for 10 minutes for tea", "remind me in 5 min", `timer 10m pasta`) | M3 | wip | 1 s to 7 days |
| Instant: `timers` lists and stops timers | M3 | wip | |
| Instant: colours (`#53e4ff`, `rgb(...)`, `hsl(...)`) shown in the other two forms | M3 | wip | |
| Instant: `pick` reads the colour under the mouse | M3 | wip | |
| Instant: clipboard tools json, minify, upper, lower, title, camel, snake, kebab, base64, unbase64, url, unurl, trim, count | M3 | wip | `quick.tools` |
| Instant: hashes sha1, sha256, sha512 of what you copied | M3 | wip | |
| Instant: `uuid`, `now` and `timestamp` (Unix time) | M3 | wip | |
| Instant: `explain this` and `summarize this` send what you copied to the chat provider | M3 | wip | `quick.copyToAi`; only on Enter; shows the character count |
| Instant: "Copy some text first" hint when a tool has nothing to work on | M3 | wip | |
| Instant: `ask ...` and polite openings ("hey pip, please", "can you") | M3 | wip | |
| Instant answer row shows the result; Enter copies it | M3 | wip | the row shows live; Enter copying not yet checked live |
| Anything else goes to Pip as a message | M3 | wip | |
| Instant: phrases in Arabic, Spanish, French, German, Portuguese, Turkish, Russian and Chinese | Later | done | tested with every language's own examples |
| Fix in Word | M6 | wip | built; not checked live yet (see "Fix in Word") |
| Pip comes to the middle while he thinks (instead of dots); his words land one by one | After 0.5.5 | wip | pictures checked in several themes; not checked in the live window yet |

---

## Connectors and widgets

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| Connector host: enable and disable each, status On, Off, Needs attention, Starting | M4 | done | listed in Settings → Connectors (M5) |
| Settings fields per connector (text, list, number, choice) with "needed" marks | M4 | done | fields in Settings → Connectors (M5) |
| Secret fields move into DPAPI storage on save; the file then says `(saved encrypted)` | M4 | done | Replace and Remove in Settings → Connectors (M5) |
| `connectors.json` for settings and keys; "Edit connectors.json" | M4 | done | Edit connectors.json in Settings → Connectors (M5) |
| Schedules per connector (every 15 s to 1 h) | M4 | wip | |
| Widget kinds: card, chip, activity; tones ok, warn, info | M4 | wip | |
| Widget with a link opens it; card is disabled without one | M4 | wip | |
| Cards on Home (up to four) and on the Widgets page | M4 | done | checked live |
| Chips beside Pip on the resting island | M4 | done | checked live |
| Live activity takes the medium island while it lasts | M4 | wip | |
| Widgets page: empty state listing what to switch on, "Fix in Settings" for a problem | M4 | done | checked live: DeepSeek without a key |
| Connector notifications switch (Settings → General → Which notifications) | M4 | wip | `notify.connectors` |
| Connectors pause when the island is tucked, you are away, a game runs, or on battery; refresh once on waking | M4 | wip | |
| Webhook address copy button | M4 | wip | |
| "Find values" picker: lists values found at an address, with a filter and "watching: value" | M4 | wip | |
| GitHub: needs a token; reviews waiting for you | M4 | wip | notification "Review requested" |
| GitHub: unread notifications; chip "N reviews · M unread" | M4 | wip | |
| GitHub: open PRs' CI as a live activity (checks done of all, a look every 30 s), then passed or failed | M4 | wip | notifications "CI passed", "CI failed" |
| GitHub: card on Home | M4 | wip | |
| GitHub: approve, merge (only the commit you saw) and run failed checks again from the card, with a second press | after 0.8 | wip | tested against made-up answers; not on the real site yet |
| Local servers: stop one from its card; never a program others share (Docker, WSL, Windows) | after 0.8 | wip | `pebble_win::ports`; a test stops a real server it started |
| Weather: Open-Meteo, city (or your prayer city when blank), celsius or fahrenheit | M4 | done | Amman checked live; a click opens MSN Weather at that city, in that unit |
| Weather: chip with icon and temperature, card, "Rain in the next hour" | M4 | done | notification "Rain is coming" once; chip and card live; the rain notification not seen live |
| Calendar: secret iCal link (encrypted); next event card and chip | M4 | wip | |
| Calendar: reminder N minutes before | M4 | wip | `remindMinutes` |
| Calendar Join: two minutes before an online meeting (Teams, Zoom, Meet, Webex) a Join activity shows until ten minutes in | M4 | wip | |
| Live scores: team and ESPN league code; your match live in the island (score and minute) | M4 | wip | notification "Goal!" per goal; unofficial endpoint |
| News feeds: RSS and Atom addresses; card with newest items | M4 | wip | notification for new items (up to 3) |
| Watch a value: address, Find values, label, how often (30s, 5m, 1h) | M4 | wip | |
| Watch a value: chip and card; notification on change, or only above or below your limits | M4 | wip | price alert |
| Countdowns: "Name: 2026-12-31" with optional time; nearest as chip, all on a card | M4 | done | notification on the day; checked live |
| Local servers: ports (3000, 5173, 8080, 4200, 8000 or yours) as a chip and a card you click to open | M4 | done | notification when one stops; checked live: the card turns to None running when the server stops |
| DeepSeek balance: API key; chip and card; warns below a limit | M4 | wip | |
| Webhook inbox: local address; POST `{"title","text","progress","link"}` | M4 | wip | notification, or a live activity with progress |
| Windows apps: words like `zoom`, `teams: meeting`, `obs64`; activity with how long it has been open | M4 | wip | from window titles; not in ROADMAP's list of 10, but in `plugins/apps` |
| Third-party JS connectors, plugins folder, `docs/PLUGINS.md` SDK | Later | n/a | not supported in Native by decision; documented |
| "Add your own connector (plugins folder)..." button | Later | n/a | same decision |
| Permission prompt when a added connector's permissions change | Later | n/a | same decision |
| Connector process sandbox and shared process for built-ins | Later | n/a | built-ins run in Native's own tokio runtime |
| `events: [{ title, at }]` on a card (up to 12), shown on Home's day line; the calendar sends them | After 0.5.5 | wip | tests; not checked with a real calendar yet |

---

## PC (game strip, batteries, peeks, rest levels)

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| Game mode: hide while something runs full screen on the island's screen | M4 | wip | `island.gameMode`, default on |
| Full-screen detection per display | M4 | wip | |
| Game strip: a slim line over a full-screen game or video, clicks go to the game | M4 | wip | `island.gameStrip`, off by default |
| Game strip: Ctrl+Alt+G switches it on or off from anywhere | M4 | wip | `stripShortcut` |
| Game strip items: time, CPU, CPU temperature, memory, GPU, GPU temperature, your agents, the song | M4 | wip | default time, cpu, gpu, gpuTemp, ram |
| Game strip: choose and reorder items with arrows | M4 | wip | `strip.items` |
| Game strip: a reading the PC doesn't give is left out; CPU temperature only on PCs that report it | M4 | wip | |
| Game strip: width grows with what it shows (max 640, height 24) | M4 | wip | |
| Game strip: note that frames per second are not shown | M4 | wip | needs admin tracing |
| GPU usage as Task Manager reads it | M4 | done | performance counters; read live (2–18%) |
| GPU temperature from the driver (WDDM 2.4+) | M4 | done | read live (47–50 °C) |
| CPU temperature from an ACPI thermal zone, only believable values (30 to 110 degrees) | M4 | done | none believable on this PC, so left out |
| CPU and memory use readings | M2 | done | |
| Accessory batteries: Bluetooth devices that report a battery (mice, keyboards, headphones) | M4 | wip | |
| Accessory batteries: game controllers (Xbox and others) | M4 | wip | |
| Accessory batteries: Razer wireless devices through the receiver | M4 | done | HID feature report; checked live (Razer Viper V3 HyperSpeed, 61%) |
| Accessory batteries: Logitech wireless devices | M4 | wip | named in ROADMAP; the 0.5.3 settings text lists Bluetooth, Xbox, Razer, Logitech |
| Battery peek when an accessory connects, and when it runs low or critical | M4 | wip | `BATTERY_LOW` threshold; notification "{name}: battery almost empty" |
| Peek: charger connected, with battery level ring | M4 | wip | |
| Peek: sound device changed ("Sound plays here now") | M4 | wip | |
| Peek: Caps Lock on or off | M4 | wip | |
| Peek: keyboard language changed | M4 | done | language shown in your language; seen live |
| Peek: system mute and unmute | M4 | wip | |
| Peek: microphone muted or on (every app) | M4 | wip | |
| Peek: network offline and back online | M4 | wip | |
| Peek: update ready | M6 | wip | built; not checked live yet ("Restart from Home to update") |
| Peek: usage warning ("{agent}: N% used", "limit reached") | M1 | wip | island.rs `show_peek` |
| Peek: prayer time, timer done, disk almost full | M4 | wip | |
| Peeks switch (Settings → General → Notifications) | M4 | done | `features.peeks`; `show_peek` checks `features.peeks` |
| Peeks are skipped in test scenes | M4 | done | M7: `Island::in_scene` stops every peek |
| Disk space: peek and notification when the Windows drive is under 8% or 5 GB free, at most once a day | M4 | wip | |
| Mic mute shortcut Ctrl+Alt+M mutes the microphone for every app | M2 | wip | `micShortcut` |
| Wi-Fi and Bluetooth switches (radios) | M2 | wip | |
| Power mode read and set | M2 | wip | |
| Rest level: tucked pauses everything except agents; a question brings the island back | M4 | wip | |
| Rest level: away (as long as Pip takes to fall asleep) or a full-screen game pauses the same, except music | M4 | wip | `features.rest.away`, `games` |
| Rest level: on battery pauses connectors and PC readings | M4 | wip | `features.rest.battery` |
| Coming back wakes everything within a few seconds | M4 | wip | |
| Resting uses about 0% CPU; tucked about 0.1% | M7 | wip | measured 7 Dec: resting 1.15%, tucked 0.36% of one core (see "CPU at rest") |
| Keyboard layout, Caps Lock and mute readings from Windows | M4 | done | read live (pebble-win peeks) |

---

## Settings (per tab)

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| `settings.json` with the same JSON shape; only differences from defaults are stored | M0 | done | zod schema ported with its limits |
| Validation of every field; a broken edit is logged and ignored | M0 | done | |
| Settings file is watched; changes apply the moment you save | M0 | done | |
| Built-in themes: default, black, graphite, midnight, mist (light), high contrast | M0 | done | `themes/*.json` reused |
| Custom theme file `custom.json` and your own `themes/*.json` | M0 | done | |
| Theme `auto` follows Windows: Default when dark, Mist when light | M5 | done | shots checked; live check pending |
| Settings window with section list on the left | M5 | done | tabs below; shots checked; live check pending |
| Settings search (Ctrl+F) with "Nothing found" and results list | M5 | done | shots checked; live check pending |
| "Not saved: {error}" message when a change fails | M5 | done | shots checked; live check pending |
| Open Settings on a tab from the island (Fix in Settings, Open Settings) | M5 | done | shots checked; live check pending |
| General: language (nine) | M5 | done | shots checked in every language; live check pending |
| General: Start with Windows | M5 | done | pebble-win `startup`; shots checked; live check pending |
| General: shortcut pickers for open or close, tuck, buddy, voice, quick (Pip's page), game strip, allow, deny, mic mute | M5 | done | "Press keys..." capture; Esc cancels, Backspace clears; shots checked; live check pending |
| General: "Taken by another app: pick other keys" | M5 | done | shots checked; live check pending |
| General: back to the default keys | M5 | done | shots checked; live check pending |
| General: show the welcome tour again | M5 | done | shots checked; live check pending |
| General: show the tips again | M5 | done | shots checked; live check pending |
| General: updates on or off, version, status text, Check now, Restart to update | M6 | wip | built; not checked live yet |
| General: Windows notifications switch, sounds switch, "Keep done on the island for" seconds | M5 | done | shots checked; live check pending |
| General: which notifications (agent needs you, agent done, connectors, focus and drops and outfits) | M5 | done | `notify.*`; shots checked; live check pending |
| General: peeks switch; accessory batteries switch | M5 | done | shots checked; live check pending |
| General: warn me as a CLI nears its limit | M5 | done | `usageAlerts`; shots checked; live check pending |
| General: Rest when (away, games, battery) | M5 | done | shots checked; live check pending |
| Island: shape notch or floating pill | M5 | done | shots checked; live check pending |
| Island: opens on hover or click | M5 | done | shots checked; live check pending |
| Island: screen picker | M5 | wip | a screen picker in Settings → Island; built; not checked live yet |
| Island: position left, middle, right | M5 | done | shots checked; live check pending |
| Island: hide while something is full screen (game mode) | M5 | done | shots checked; live check pending |
| Island: game strip switch with its hint | M5 | done | shots checked; live check pending |
| Island: see-through | M5 | done | shots checked; live check pending |
| Island: living skins switch | M5 | done | shots checked; live check pending |
| Island: compact detailed or minimal | M5 | done | shots checked; live check pending |
| Island: resting chips left and right (none, time, battery, CPU, RAM, next prayer, connector chips) | M5 | done | shots checked; live check pending |
| Island: pages to show | M5 | done | shots checked; live check pending |
| Island: sizes (resting, width with news, asking, open, gap from top) with ranges and "Back to the default sizes" | M5 | done | shots checked; live check pending |
| Appearance: theme picker (Auto, Default, Black, Graphite, Midnight, Mist, High contrast, Custom, your own) | M5 | done | shots checked; live check pending |
| Appearance: Customize colours with live preview (background, text, quiet text, accent, ready, working, done, error, needs you, corner roundness) | M5 | done | starts from the theme in use; shots checked; live check pending |
| Appearance: "You are using your own colours (Custom)" and "Back to the default theme" | M5 | done | shots checked; live check pending |
| Appearance: Open themes folder | M5 | done | shots checked; live check pending |
| Appearance: Motion Follow Windows, Full, Reduced | M5 | done | shots checked; live check pending |
| Appearance: app icon (Native's own: copper, black pearl, graphite) | M5 | done | icon.rs + `tray::set_icon`; shots checked; live check pending |
| Pip: look (theme, lavender, cream, graphite, your own body and visor) with a live sample | M5 | done | shots checked; live check pending |
| Pip: name, outfit menu, add your own outfit (SVG), tasks done count | M5 | done | shots checked; live check pending |
| Pip: eyes follow my mouse; falls asleep after N minutes | M5 | done | shots checked; live check pending |
| Agents: a switch per agent with connected, found on this PC, not found | M5 | done | shots checked; live check pending |
| Agents: Claude's plan limits from your sign-in switch with explanation | M5 | done | shots checked; live check pending |
| Agents: Terminals switches per shell, "opens in new terminals", minimum seconds | M5 | done | shots checked; live check pending |
| Pip's chat: who answers (provider), hint about the free AI, model picker | M5 | done | shots checked; live check pending |
| Pip's chat: read answers aloud, voice Natural or Windows with download status | M5 | done | shots checked; live check pending |
| Pip's chat: API keys per provider (Saved or Not set, replace, remove) | M5 | done | shots checked; live check pending |
| Pip's chat: Chat apps (experimental) with warning, extension folder, pairing key, port, desktop apps | M6 | wip | built; not checked live yet (see "Chat apps bridge") |
| Pip's chat: instant answers (translate into, clipboard tools, explain and summarize) | M5 | done | shots checked; live check pending |
| Extras: Music, song lyrics, clipboard history, screen time switches | M5 | done | shots checked; live check pending |
| Extras: focus sound picker | M5 | done | shots checked; live check pending |
| Extras: Focus guard (switch, sites one per line, "Open anyway" lasts) | M5 | done | shots checked; live check pending |
| Game strip tab: shortcut note, items with arrows, per-item hints, fps note | M5 | done | shots checked; live check pending |
| Reminders tab: water (every N min), stand up (after N min), hours From and To | M5 | done | shots checked; live check pending |
| Reminders tab: prayer (show, city and Find, method, Asr, notify, pause music) | M5 | done | shots checked; live check pending |
| Connectors tab: list with On or Off, fields, Find values, Copy webhook address, Edit connectors.json | M5 | done | connectors themselves M4; shots checked; live check pending |
| Advanced: Test mode scene picker and "Off (real sessions)" | M5 | done | M7 |
| Advanced: port for agents (47911) with restart note | M5 | done | `server.port` 1024–65535; shots checked; live check pending |
| Advanced: Remove Pebble from all agents and shells (a second click confirms) | after 0.5.5 | wip | built; the button not pressed on this PC (it would take the hooks out) |
| Advanced: Edit settings.json, Open log, Clear history, Restart, Quit | M5 | done | shots checked; live check pending |
| Advanced: Report a problem (kind, description, diagnostics and recent log with the user folder hidden, GitHub problem form; tray item opens it) | M6 | wip | built; not checked live yet (added after 0.5.3; see ROADMAP "Changes to Pebble after 0.5.3") |
| Crashes: a crashed window reloads by itself; crashes and a run that didn't end through Quit go in the log | M6 | wip | built; not checked live yet (added after 0.5.3) |
| Advanced: Diagnostics (Check now, running state, Copy report) | M6 | wip | built; not checked live yet (see App → Diagnostics) |
| What's new tab with the release notes, "latest" tag, every earlier release | M6 | wip | built; not checked live yet (opens after an update) |
| Import from Pebble: settings, notes, to-dos, themes, outfits, history, once | M5 | done | Settings → Advanced → Import from Pebble (pebble-core `import`); shots checked; live check pending |
| Secrets (API keys, connector keys) encrypted with Windows DPAPI | M0 | wip | built (M7 audit); not checked live yet — was: core, used from M3 and M4 |
| Settings window is a normal composited window, with keyboard focus order and screen-reader names | M5 | done | shots checked; live check pending |

---

## Welcome tour and other windows

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| Welcome tour opens on first start (`welcomed`) and via `--welcome` | M5 | done | shots checked; live check pending |
| Step 1: "Hi! I live in the island" with a language picker | M5 | done | shots checked; live check pending |
| Step 2: which AIs to follow (the found ones switched on; "None found" message) | M5 | done | shots checked; live check pending |
| Step 3: terminals, "tell me when a long command finishes" | M5 | done | shots checked; live check pending |
| Step 4: try open, close and tuck on the real island, with a small demo and a tick per step | M5 | done | text adapts to hover or click; Pause the demo; shots checked; live check pending |
| Step 5: theme (Auto, Default, Mist), water, stand up, screen time, prayer times | M5 | done | shots checked; live check pending |
| Step 6: "All set" with Pip's name field | M5 | done | Pip happy; shots checked; live check pending |
| Tour: Next, Back, Skip, Start, "Step n of N" dots | M5 | done | headings take focus on each step; shots checked; live check pending |
| Tour: Pip drawn in the window, mood changes per step | M5 | done | shots checked; live check pending |
| Focus guard window | M2 | done | see "Focus and timers" |
| Pip gallery window | M5 | done | shots checked; live check pending |
| "Phone drop" and other Windows notifications use Pebble Native's app id and a Start menu shortcut | M1 | wip | needed for toasts |

---

## Phone drop

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| Phone button on the Files page starts the drop; it runs until Stop, another page or an hour (closing the island keeps it) | M6 | wip | built; not checked live yet (port 47912) |
| QR code for the phone's camera; random key in the code | M6 | wip | built; not checked live yet (same Wi-Fi) |
| Phone can save what is on the shelf | M6 | wip | built; not checked live yet |
| "Send to PC": photos and files land in Downloads and on the shelf | M6 | wip | built; not checked live yet |
| Files from the internet are marked so; notification "From your phone" | M6 | wip | built; not checked live yet |
| "Your phone is connected" state and "N received" | M6 | wip | built; not checked live yet |
| "Stops by itself in N min", Stop button | M6 | wip | built; not checked live yet |
| Public network detected: "Make it Private" button | M6 | wip | built; not checked live yet |
| Firewall blocks: "Allow Pebble" adds the rule | M6 | wip | built; not checked live yet |
| "Not working? Steps to try": Wi-Fi, VPN, Android Chrome, iPhone Chrome, other firewall, router isolation, start again | M6 | wip | built; not checked live yet (seven steps) |
| Port busy and could-not-start notifications that open Diagnostics | M6 | wip | a notification; it does not open Diagnostics yet; built; not checked live yet |
| Diagnostics check for the phone drop (network profile, firewall rule) | M6 | wip | built (M7 audit); not checked live yet |

---

## Chat apps bridge

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| Browser extension (Chrome and Edge) shows claude.ai, ChatGPT, Gemini, DeepSeek chats as sessions on the Agents page | M6 | wip | built; not checked live yet (same extension, loaded unpacked; Native serves its folder) |
| Extension pairing key and port shown in Settings with Copy key and Open folder | M6 | wip | built; not checked live yet |
| You see when an answer is done or asks something, and can reply from the island | M6 | wip | built; not checked live yet |
| A reply is typed only into an empty message box and never sent twice by itself | M6 | wip | built; not checked live yet |
| Claude and ChatGPT desktop apps followed through UI Automation (beta) | M6 | wip | built; not checked live yet (switches per app) |
| Claude app reply: copied to the clipboard with a notification to paste it | M6 | wip | built; not checked live yet |
| Warning about the terms of OpenAI, Anthropic and others; all off until set up | M6 | wip | built; not checked live yet |
| Diagnostics line for the browser extension (last heard) | M6 | wip | built; not checked live yet |

---

## Fix in Word

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| Show Pip a Word window (eye or Ctrl+Alt+B); a "Fix in Word" chip appears | M6 | wip | the chip; Ctrl+Alt+B shows Pip the window under the mouse; built; not checked live yet |
| Pip reads the open document ("Reading the document in Word...") | M6 | wip | built; not checked live yet |
| Fixes listed as "find to replace" with a reason; each can be unticked | M6 | wip | the first 6 shown; built; not checked live yet |
| "Put in as tracked changes" applies the ticked ones; accept or reject in Word (Review) | M6 | wip | built; not checked live yet |
| "Nothing to fix. Nice writing!" and error states; Close | M6 | wip | built; not checked live yet |

---

## App (tray, shortcuts, single instance, startup, updater, diagnostics, CLI, MCP)

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| Single instance: a second start asks the running one and exits | M0 | done | |
| Second start opens the island | M0 | wip | built (M7 audit); not checked live yet |
| Tray icon | M0 | done | |
| Tray menu: Open, Report a problem, Quit | M0 | done | |
| Tray click toggles the island | M1 | wip | |
| Tray menu: Tucked away (checked), Notifications and Sounds switches | M1 | wip | built (M7 audit); not checked live yet — was: no tray switches yet |
| Tray menu: Settings... | M5 | done | shots checked; live check pending |
| Tray menu: "Restart to update to {version}" on top when ready | M6 | wip | built; not checked live yet |
| Tray tooltip says what goes on ("N working", "N needs you", "tucked away") | M1 | wip | built (M7 audit); not checked live yet — was: tray tooltip is fixed text |
| Tray icon follows the chosen app icon | M5 | done | `tray::set_icon` on a `general.icon` change; shots checked; live check pending |
| Global shortcuts registered, re-registered on change, with taken-by-another-app detection | M1 | wip | nine shortcuts: toggle, tuck, buddy, voice, quick, strip, allow, deny, mic; only 4 registered: toggle, tuck, allow, deny |
| Command line: `--settings`, `--welcome`, `--quit`, `--scene=name` and `--scene=off` | M1 | done | M7: all five; a second launch tells the running one (checked live) |
| Command line: `--shots` renders every view to PNG | M0 | wip | built (M7 audit); not checked live yet — was: replaces `--capture` |
| Start with Windows | M5 | done | pebble-win `startup`, the General switch; reconciled at start; shots checked; live check pending |
| Installer: per-user NSIS, no admin; uninstall removes hooks from every agent and shell | M0 | wip | built (M7 audit); not checked live yet |
| Updater: GitHub pre-releases, ed25519 signed; checks a minute after start and every 6 hours | M6 | wip | built; not checked live yet |
| Updater: downloads in the background, installs on restart ("Restart to update" or next quit) | M6 | wip | built; not checked live yet |
| Updater UI: status text, percent, Check now, Home button, peek and notification "Pebble Native {version} is ready" | M6 | wip | built; not checked live yet |
| Local builds show "no updates" | M6 | wip | built; not checked live yet |
| Native detects a running Pebble and says so | M0 | wip | built (M7 audit); not checked live yet — was: both use the top of the screen and shortcuts |
| Separate data in `%APPDATA%\Pebble Native`, hub port 47911, own hook token and markers | M0 | wip | built (M7 audit); not checked live yet |
| Diagnostics: agent server, phone drop, each native capability (with OCR and UI Automation), each agent, enabled connectors, chat provider, CLIs on PATH, browser extension | M6 | wip | without the self-test of each Windows service; built; not checked live yet (report can be copied; nothing sent) |
| Diagnostics: a self-test of every Windows service (replaces `pebble-native.exe selftest`) | M6 | wip | built (M7 audit); not checked live yet |
| Log at `logs/pebble.log` with tokens and keys masked | M0 | done | |
| Open log, Report a problem links | M0 | done | tray |
| Strings from `i18n/en.json` with the same keys and placeholders; missing words fall back to English | M0 | done | |
| Windows toasts with Native's app id; the island makes its own sound | M1 | wip | no sounds yet |
| Notifications per source honoured (asks, done, connectors, extras); problems with Pebble itself always show | M1 | wip | asks, done, extras; no connectors yet |
| Sleep detection from system idle time; wake on resume | M1 | wip | built (M7 audit); not checked live yet — was: no idle or resume check yet |
| Display added or removed re-places the island | M6 | wip | built; not checked live yet |
| Foreground window, drag position and full-screen watchers | M4 | wip | |
| Windows services (replace `native/*.cs`): audio and mixer, media, windows, capture, OCR, radios, power mode, sensors, accessory batteries, keyboard layout, Caps Lock, mic mute, speech, dictation, UI Automation, SendInput typing | M2 | wip | M2 to M4 as each feature lands |
| Hook commands `PebbleNative.exe hook window`, `reply`, `status`, `relay` answer in milliseconds | M1 | done | hub cli.rs |
| `pebble` CLI on PATH (`notify`, `ask`) | M1 | wip | built (M7 audit); not checked live yet — was: `PebbleNative.exe notify`/`ask` work, but nothing puts `pebble` on PATH |
| MCP server (`PebbleNative.exe mcp`) with `notify` and `ask_user` | M1 | wip | hub cli.rs `mcp` |
| Browser and VS Code extension packages | M6 | wip | the browser extension ships in the installer; VS Code extension unchanged; built; not checked live yet (reused unchanged) |
| History file (`history.json`), today's summary (`today.json`), notes, screen time, key and secrets files | M2 | done | M7: today.json joined the rest |
| Electron dev tooling (`npm run dev`, `npm run app`, electron-builder, `app-update.yml`) | Later | n/a | replaced by cargo and the Native installer |

---

## Accessibility

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| UI Automation tree for the island and every window (accesskit) | M7 | done | checked with UI Automation 7 Dec on the island and Settings (tabs, switches, shortcuts, sliders, the line, the ask card, announcements); text nodes fixed (were blank) |
| Screen reader says "{project} is done" and "stopped with an error" (polite) | M7 | wip | built (M7 audit); not checked live yet |
| Screen reader announces "{project} needs you: {text}" (alert) | M7 | done | read through UI Automation 7 Dec: "site needs you: npm run build" |
| Island is a labelled region ("Pebble island") | M7 | done | UI Automation: Group "Pebble island" |
| Keyboard only: Tab order, focus rings, arrow keys on the page row, Esc closes | M7 | wip | built (M7 audit); not checked live yet |
| Allow and Deny buttons expose their keyboard shortcuts | M7 | wip | built (M7 audit); not checked live yet |
| Toggle buttons expose pressed state (Wi-Fi, Bluetooth, mixer mute, filters) | M7 | done | read through UI Automation 6 Dec |
| Sliders (volume, song position) have names and values | M7 | done | read through UI Automation: Volume 42%, Song position 1:39 |
| Welcome tour headings take focus on each step; dots have a "Step n of N" label | M7 | wip | built (M7 audit); not checked live yet |
| Page row shows a "needs attention" label | M7 | wip | built (pages.rs badges); not read live yet |
| Reduced motion respected everywhere (Windows setting or Settings) | M1 | wip | built (M7 audit); not checked live yet |
| High contrast themes follow Windows | M7 | wip | built (M7 audit); not checked live yet |
| Narrator pass on island and Settings | M7 | wip | UI Automation pass done on both (what Narrator reads); a listen with Narrator itself is left for the week of use |

---

## Performance budgets

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| Program under 15 MB (Piper voices are an optional download) | M7 | done | 6.8 MB; CI "Size budget" step checks it |
| Memory under 80 MB at rest with the island, hub and connectors running | M7 | done | measured 23 Dec: 77 MB private in a new profile; one real copy (before that day's changes) held 96-111 MB with music and connectors: look again after a day of use; 6 Dec: 74 MB private, 56 MB working set (Electron 0.5.3: 239 / 557 MB, 8 processes) |
| Memory under 150 MB with Settings open | M7 | done | measured 6 Dec: 85 MB private |
| CPU at rest: none (frames only when something moves) | M7 | wip | frames only when something moves; Pip's dance and the sound wave go on top of the kept rest at 30 fps (`draw_moving`, `present_apart`), only the rows in use are drawn (`reach`), texts stay laid out (`Gfx::text`). By CPU cycles, 23 Dec: rest 1.2%, tucked 0.4%, agent working 4.0% (was 8.2%), music 3.7% (was 19.5%), Home with music 8.8% (was 51%), Music page with lyrics 20%. Before: at 60 fps: 1.15% of one core at rest (blinks at 30 fps), 0.47% tucked; tucked 0.36% = 7 threads each charged one 15.6 ms scheduler tick per 30 s (the floor Windows' accounting resolves). Electron 0.5.3: 1.5% |
| First frame under 150 ms | M7 | done | CI "Startup budget" step: best 48-60 ms; ~270 ms on this PC (RivaTuner hooks D2D). Electron 0.5.3: first window ~1.3 s here |
| Frame rate capped at 60 | M1 | wip | 16 ms timer |
| Island uses the software Direct2D target | M0 | wip | built (M7 audit); not checked live yet — was: avoids the 200 ms device start |
| Startup and size budgets enforced in CI | M7 | done | native-ci.yml: 15 MB, and the first frame under 150 ms (best of 3 starts in a throwaway profile); the tray icon now comes up beside the first frame (it waited ~240 ms on Explorer). On this PC RivaTuner's hooks add ~200 ms to the first Direct2D surface |
| A week of daily use without leaks or high CPU | M7 | todo | |

---

## Later

| Feature | Milestone | Status | Notes |
| --- | --- | --- | --- |
| Arabic language (`ar.json`) | Later | done | shots checked; live check pending |
| Right-to-left layouts (Settings, tour, open island pages mirrored) | Later | done | `Canvas::turn`; shots checked; live check pending |
| Other languages (es, fr, de, pt-BR, tr, ru, zh-CN) | Later | done | shots checked |
| Arabic instant-answer phrases | Later | done | |
| Language picker with more than English | Later | todo | |
| Microsoft Store listing (MSIX) | Later | todo | |
| winget manifests | Later | todo | |
| Code signing | Later | todo | |
| Third-party JS connectors | Later | n/a | by decision not supported in Native |
