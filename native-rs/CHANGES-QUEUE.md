# Changes queued for Native

Changes to Pebble that landed after the milestone they belong to was finished (see `ROADMAP.md` → "Changes to Pebble after 0.5.3"). Each is done in the next milestone, with a row in `PARITY.md`.

| Change in Pebble | What Native needs |
| --- | --- |
| **Remove Pebble from all agents and shells** (Settings → Advanced, Pebble 0.5.5) | A button that does what `--remove-hooks` does: every connected agent is disconnected and switched off (so it stays off), and every terminal profile block is removed. It takes a second click to confirm ("Click again to remove"). Its hint says to do this before uninstalling. Native's uninstaller already runs the removal, so here it is for people who want Pebble out of their tools without uninstalling. |
| **Terminal hooks follow the app** (at start, Pebble 0.5.5) | At start, a terminal profile block that was written for another helper path (Pebble Native installed to another folder) or other settings is written again as it is now. A profile without the block is left alone. Electron: `terminals.refresh` in `app/main/agents/terminals.ts`. |
