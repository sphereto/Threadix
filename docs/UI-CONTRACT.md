# UI contract

The interface talks to the backend only through Tauri commands and events. In this app the single source of
truth is the code, and `scripts/check-contract.mjs` (run in CI) fails on any drift:

| where | what it holds |
|---|---|
| `src-tauri/build.rs` (`COMMANDS`) | every command, grouped by area. Each gets an `allow-<command>` permission |
| `src-tauri/src/lib.rs` (`generate_handler!`) | the commands actually registered. Must equal the list above |
| `src-tauri/capabilities/ui.json` | the trusted interface (main window, overlay, popout): every non-`content_*` command |
| `src-tauri/capabilities/content.json` | **web pages**: exactly `content_report`, `content_shortcut`, `content_scroll` |
| `src/lib/tauri.ts` and callers | the interface's calls (`call("name", args)`), plus a mock backend for browser-only development |

## Adding a command

1. Write it in `src-tauri/src/`.
2. Add its name to `COMMANDS` in `build.rs` and to `generate_handler!` in `lib.rs`.
3. Add `allow-<command-with-hyphens>` to `capabilities/ui.json`.
4. Call it from the interface, and add it to the mock in `src/lib/tauri.ts` if you use `npm run dev` in a browser.
5. `node scripts/check-contract.mjs`.

## The security rule

Web pages are the least trusted thing in the app. They must only ever be able to call the three `content_*`
commands. The check fails if anything else is added to `capabilities/content.json`.
