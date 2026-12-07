# v1 scope

> **Status:** this page was written for the earlier shell. The app is being merged with a newer browser build (see [`MERGE.md`](MERGE.md)); the security-core parts (`crates/storage`, `crates/security`) still apply as written, the shell parts are being revised.


Principle: only solid core features. Everything else is added later, one at a time, each with tests.

## In v1
- Lock screen: 6-digit PIN or a 12+ character passphrase (Argon2id), escalating lockout
- Encrypted cookie vault (XChaCha20-Poly1305), atomic writes, backup copy
- Isolated sessions (one per tab), created only after unlock, lazy-loaded on first use
- Tabs, address bar, reload, back, forward
- Layout presets: single, 2 columns, 3 columns
- Suspend hidden sessions (instead of destroying them)
- Downloads to a chosen folder, sign-in pop-ups, simple error page with retry
- Single instance per drive, drive-removed warning, window size and position remembered
- Core shortcuts: new tab, close tab, next/previous tab, reload, lock

## Status
Built, awaiting Windows testing: lock screen, vault, sessions, layouts, downloads, popups, window state,
single instance, error panel + watchdog, in-page shortcuts, settings (change secret, idle unload,
diagnostics, auto-lock, pause hidden sessions), save-failed banner, file logging, drag to reorder tabs,
file drops into chat pages, shared vs isolated tabs, encrypted history.
Still open: the three WebView2 spikes (see ARCHITECTURE.md), code signing.

## Not in v1 (revisit later)
Smart layout, tab colour/pin/duplicate, command palette, Lite mode, animated visuals, idle auto-lock,
macOS and Linux, code signing, in-app updates.

## Decisions
- Shell: Tauri 2 (small binary). Windows WebView2 only for now.
- Core has no Tauri types. The app crate is glue only.
- No layout math in Rust: the UI measures and sends frames, Rust applies them.
- Menus and dialogs must not hide the sessions (overlay window, to be proven in a spike).

## Spikes to run on Windows before the app crate is locked
1. Can sessions share one WebView2 browser process using separate profiles (isolation without N process trees)?
2. Can a hidden session be suspended and resumed with its page intact?
3. Can a menu/dialog window sit above the session webviews without hiding them?
