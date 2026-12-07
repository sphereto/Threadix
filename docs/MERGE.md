# Merging the browser build with the security core

Threadix is two pieces of work being joined, one milestone at a time, with a CI portable build after each
so every step can be tested on real Windows before the next.

| from the browser build (`src/`, `src-tauri/`) | from the security core (`crates/`, CI, scripts) |
|---|---|
| the interface and its look and feel | PIN or passphrase lock, Argon2id, lockout (`crates/security`) |
| native page views and a batched layout manager | encrypted vault, history, workspace and state files (`crates/security`, `crates/storage`) |
| the popout overlay window | address resolver, workspace model, downloads model (`crates/storage`) |
| the injected page script (favicon, history, scroll, shortcuts) | CI: format, clippy, tests, version and contract guards |
| downloads with live progress | Build, Test build and Release workflows |
| the AI workstation, broadcast prompt, new-tab page | first-run test plans, diagnostics |

## Milestones

| | what | status |
|---|---|---|
| **M1** | **Parity import.** The browser build, unchanged in behaviour, inside this repo and its CI. Tauri 2.13. | **done** |
| M2 | Lock screen. Settings, tabs, history, bookmarks and the downloads list move from plain JSON into the encrypted stores. Wipe working data on lock. | next |
| M3 | Your model: shared tabs on top, isolated sessions as toolbar chips that toggle into resizable panes (no 1/2/3/4 presets), the address bar opens new tabs. See [`LAYOUT.md`](LAYOUT.md). | |
| M4 | Auto-lock when idle, pause hidden sessions (low memory, suspend), stuck-page error panel. | |
| M5 | Hardening: per-page token on the `content_*` commands, navigation and new-window rules (sign-in stays a popup), local-storage snapshots, site permission prompts. | |
| M6 | Clean-up: docs, UI behaviour tests in CI, drop leftovers. | |

## What M1 deliberately does **not** change

- There is **no lock screen yet**. Nothing is encrypted yet. In portable mode the whole web profile (cookies,
  logins, local storage) sits unencrypted in `ThreadixData/` beside the exe. Do not use M1 builds for anything
  sensitive on a drive you could lose.
- Any web page can call the three `content_*` commands (they are validated and rate-limited, but a page could
  e.g. ask for a tab to close). The planned per-page token (M5) removes that.
- The browser build's Rust code has no unit tests of its own yet; the crates under `crates/` have 77.

## Guards that already protect the merge

- `scripts/check-contract.mjs`: every backend command is registered in three places and has a permission; the
  interface only calls commands that exist; and **web pages may use only the three `content_*` commands**.
- `scripts/check-tauri-versions.mjs`: the Tauri crate and the npm packages stay on the same minor version.
- CI runs both, plus formatting, clippy with warnings denied, the Rust tests and the UI build.

Notes on how the browser build works (layout, overlay, injected script, lessons learned) are in
[`BROWSER-NOTES.md`](BROWSER-NOTES.md).
