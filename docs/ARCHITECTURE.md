# Architecture

> **Status:** this page was written for the earlier shell. The app is being merged with a newer browser build (see [`MERGE.md`](MERGE.md)); the security-core parts (`crates/storage`, `crates/security`) still apply as written, the shell parts are being revised.


```
crates/storage    paths, atomic writes, settings, ids          (no crypto, no UI)
crates/security   secret rules, Argon2id, key wrap, lockout, vault   (no UI)
src-tauri         Tauri shell: commands -> services -> host     (Windows)
src               Preact UI: features/, lib/api.ts, pure layout.ts
```

Dependencies point one way: `src-tauri -> security -> storage`. The two crates know nothing about
Tauri, so everything that matters for correctness is unit-tested without a window.

## Shell (src-tauri/src)

| module | job |
|---|---|
| `commands/` | the only functions the UI can call. Validate, delegate, return. |
| `workspace` | services: apply frames, save logins, lock, shutdown, background upkeep |
| `host` | owns the session webviews. **The seam for WebView2-specific work** (shared-process profiles, suspend/resume): replace its internals without touching commands or UI |
| `state` | keys, vault data and settings behind short-lived locks |
| `shell` | startup, single-instance guard, main window |
| `error` | one `ApiError` shape for the UI |
| `address` (in `storage`) | what the address bar does with typed text: open a web address or search, with refusal of `javascript:`/`file:` etc. |
| `idle` | time since the last key press or mouse move anywhere (Win32 `GetLastInputInfo`), for auto-lock. Off-Windows it reports nothing, so auto-lock never fires |
| `platform` | the only WebView2-specific (and only `unsafe`) code: low-memory target when hidden, suspend after a delay, resume on show. No-op off Windows. **Compiled only by CI on Windows.** |
| `popout` | menu / downloads / settings as small webviews on top of the pages (the only way to draw above native views); one at a time, closed when a page view opens |
| `downloads` | chooses where and under what name a download is saved, records it, and opens or reveals it by id only (programs are never launched) |
| `watchdog` | spots pages that never finish loading (45 s); the UI shows an error panel in that column |
| `shortcuts` | keys that keep working while a chat page has focus, relayed through a per-session token over `window.open` |
| `logging` | `logs/threadix.log`, rotated at 1 MB; never records secrets, cookies or full addresses |

## Workspace data

Three encrypted files hold everything that describes what you are doing, all saved only when they change
(`persisted.rs`) and wiped from memory on lock:

| file | holds |
|---|---|
| `workspace.bin` | shared tabs, isolated sessions, open panes, pane widths (`storage::workspace`) |
| `state.bin` | the interface's own key/value state: recents, shortcuts, bookmarks, preferences (`storage::kv`) |
| `history.bin` | history of shared tabs |
| `downloads.bin` | the downloads list (names and addresses; the files themselves are not ours to touch) |
| `focus.bin` | minutes of use per day |

The plain `settings.json` keeps only non-private preferences (auto-lock, memory options, search engine,
window position).

## UI contract

The interface talks to the backend only through the commands and events in `docs/UI-CONTRACT.md`.
`scripts/check-contract.mjs` runs in CI and fails if Rust, `src/lib/api.ts` and that document disagree.

## Data flow

1. The UI measures its content area and sends frames (`set_frames`). Rust holds **no layout math**.
2. `host` creates each session webview on first show (lazy), restores its cookies, then navigates.
3. Every 30 s, and on lock or exit, cookies are read back into the vault (a session that reads
   empty keeps its old entry).
4. A save that fails (drive pulled?) is retried every 30 s and the UI shows a warning banner.
5. A session that fails to load is left out of the frames, so its webview is hidden and the UI's own
   error panel shows through. This is how the UI shows anything over a session without overlays.
6. Lock closes all sessions, deletes the on-computer webview data, and drops the key.

## Shared and isolated sessions

Each session is **shared** or **isolated** (`storage::settings::Isolation`), chosen when it is added.

| | Shared (browser-like) | Isolated |
|---|---|---|
| WebView2 data folder | one folder, `shared/`, for all shared tabs | its own, `<session id>/` |
| Logins, cache, local storage | shared by every shared tab | its own |
| Browser process | shared (one process tree) | one per session |
| Cookies in the vault | one jar, key `@shared` | one jar per session id |
| History | recorded (encrypted `history.bin`) | never recorded |

Rules that follow from this (see `host.rs`): the first shared tab restores the shared cookies and later
ones do not (so newer cookies are never overwritten); autosave reads the shared jar from one live shared
tab; removing a shared tab forgets the shared jar and folder only when it was the last one. Sessions
saved before this option existed load as isolated. Only cookies survive a lock: cache, local storage and
history-in-the-webview are wiped with the host data, which is the point. Our own history file is the only
browsing record kept, and it is encrypted.

## Editions

One binary, two layouts, chosen at startup (`storage::paths`):
- **Portable**: `ThreadixData/` beside the exe.
- **Installed**: `uninstall.exe` beside the exe -> `%APPDATA%\Threadix`.
- `THREADIX_DATA_DIR` overrides both.

## Decisions still open (spikes on Windows)

1. Can sessions share one WebView2 process using separate profiles?
2. ~~Suspend/resume~~ implemented in `platform.rs` (untested on hardware): hidden sessions get a low memory target at once and are suspended after 10 min by default. Confirm they resume with the page intact and measure the saving.
3. Can menus/dialogs float above session webviews? (Today: the UI avoids overlays entirely.)
