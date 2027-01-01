# Pebble Native (beta)

Pebble rebuilt as a native Windows app in Rust: no web view, Node or .NET. The plan is [ROADMAP.md](ROADMAP.md); what
already works, feature by feature against Pebble 0.5.3, is [PARITY.md](PARITY.md).

It is a separate app (`PebbleNative.exe`, data in `%APPDATA%\Pebble Native`), so it installs next to Pebble. Run only
one of them at a time: both sit at the top of the screen.

## Build and run

Needs Rust (stable) and the Windows SDK (for the resource compiler).

```
cd native-rs
cargo run --release                     # the app
cargo test                              # every crate's tests
cargo run --release -- --shots shots    # every view as a PNG, for each theme
cargo run --release -- --field-test     # a window with one text field (typing, emoji, IMEs)
cargo run --release -- --quit           # quit the running copy
```

## Layout

| Crate | What it is |
| --- | --- |
| `pebble-core` | settings (Electron Pebble's JSON shape), themes, the words (`i18n/`, nine languages), log, DPAPI secrets |
| `pebble-ui` | the toolkit: Direct2D and DirectWrite, the layered island window, flexbox layout (taffy), springs, text fields with IME, accessibility (AccessKit) |
| `pebble-island` | the island: its outline, Pip, modes and pages |
| `pebble-update` | updates from `native-v*` GitHub pre-releases, verified with an ed25519 signature |
| `pebble-sign` | signs installers for the release workflow |
| `pebble-app` | `PebbleNative.exe`: wires it all together |

## Releases

A tag `native-v0.N.0` runs `.github/workflows/native-release.yml`: build, test, the NSIS installer
(`installer/PebbleNative.nsi`), its signature, and a GitHub **pre-release** (never "latest", so Pebble's own updater,
the Store and winget are untouched). It needs `release-notes/<version>.md` and the `PEBBLE_NATIVE_SIGNING_KEY` secret.
