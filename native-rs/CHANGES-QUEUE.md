# Changes queued for Native

Changes to Pebble that landed after the milestone they belong to was finished (see `ROADMAP.md` → "Changes to Pebble after 0.5.3"). Each is done in the next milestone, with a row in `PARITY.md`.

| Change in Pebble | What Native needs |
| --- | --- |
| (nothing waits) | |

Done outside a milestone (2026-12-26): the new look of both apps, one surface (thin edge, lit top, short shadow) and one motion scale: Settings with sidebar icons and key caps, icon tiles and spinner → tick → fold on widget rows, battery gauges, Pip's one-piece message box and globe, the week's gradient bars. Cost against the build before it: the same at rest (75 MB), about 7 MB more with a page open and 20 MB more with Settings open (Direct2D's software gradients).

- **Pip as a glass pearl: done in Native (2027-01-01).** `pearl.rs`, the bump in `shape.rs`, `pip.style` (`pearl` default, `robot`). Copper at rest in the default theme, like the app icon, where Pebble is violet. Tested live by the user.
