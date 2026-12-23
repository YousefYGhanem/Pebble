# Changes queued for Native

Changes to Pebble that landed after the milestone they belong to was finished (see `ROADMAP.md` → "Changes to Pebble after 0.5.3"). Each is done in the next milestone, with a row in `PARITY.md`.

| Change in Pebble | What Native needs |
| --- | --- |
| Usage forecast and reset notice | `forecast`, `limitNow`, `usageNow` of `app/shared/today.ts` in pebble-extras; the ghost part and "at this pace" line on Agents → Usage; the forecast in the 75%/90% alerts; a peek and a toast when a limit at 90% or more starts over (`waitForReset`) |
| Keep the PC awake while an agent works | `features.keepAwake` (off); `SetThreadExecutionState(ES_CONTINUOUS \| ES_SYSTEM_REQUIRED)` while a session runs and the PC is plugged in; the cup in the Agents footer, a switch in Settings → Notifications |
| Week view (Agents → History) | `past` and `costs` in today.json, `weekOf`, `addCost` (the status line's `cost.total_cost_usd`); `WeekView.svelte`: bars that rise, the pointed-at day in the large digits, tasks/time/cost |
| Card rows with buttons | `WidgetRow`, `pebble.onAction`, a second press with a fill that runs out (`WidgetRows.svelte`); GitHub approve / merge (with the shown sha) / run failed checks again |
| Stop a dev server from its card | `app/main/connectors/ports.ts`: who listens on the port, never a shared program (Docker, WSL, Windows); `GetExtendedTcpTable` instead of netstat |
