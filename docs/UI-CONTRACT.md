# UI contract

Everything the interface can ask of the backend, and everything the backend tells the interface.
The UI never touches files, webviews or secrets directly. It calls these commands and listens to
these events, nothing else. `scripts/check-contract.mjs` (run in CI) fails if this page, `src/lib/api.ts`
and the Rust commands disagree, so update all three together.

How to call: `invoke("command_name", { arg: value })` with the **exact argument names below**
(`src/lib/api.ts` wraps this). A failed call rejects with an `ApiError` (see Errors).

## Two rules every UI must follow

1. **Session pages are native views that sit on top of the UI.** HTML cannot be drawn over them.
   The UI tells the backend where to put them with `set_frames` and may only draw in the space it
   leaves free. Anything that must appear *over* a page (menus, permission bubbles) needs the
   overlay window (planned, Phase 1b).
2. **Everything except `security_status`, `get_diagnostics` and the unlock commands requires an
   unlocked app** and fails with code `locked` otherwise.

## Commands

### Security
| command | args | returns |
|---|---|---|
| `security_status` | none | `{ configured, unlocked, kind: "pin"\|"passphrase"\|null, failed_attempts, retry_after_secs }` |
| `setup_secret` | `secret` | `{ warning }` first run: sets the PIN or passphrase and unlocks |
| `unlock` | `secret` | `{ warning }` (`warning` is set if saved logins could not be read) |
| `lock` | none | `{ warning }` closes every session, wipes working data |
| `lock_and_quit` | none | nothing; the app exits |
| `change_secret` | `old`, `new` | nothing |

### Sessions (tabs)
| command | args | returns |
|---|---|---|
| `get_workspace` | none | `{ sessions: Session[], layout, portable }` |
| `add_session` | `title`, `input`, `isolated` | `Session`. `input` is raw address-bar text; the backend resolves it. `isolated: false` = shared tab |
| `remove_session` | `id` | nothing |
| `rename_session` | `id`, `title` | nothing |
| `move_session` | `id`, `to` (index) | nothing |
| `navigate` | `id`, `input` | `Resolved`. Raw address-bar text, resolved by the backend |
| `resolve_address` | `input` | `Resolved` without navigating (for "Search for ..." hints) |
| `session_nav` | `id`, `action: "reload"\|"back"\|"forward"` | nothing |
| `session_retry` | `id` | nothing (reloads a session that failed to load) |
| `focus_session` | `id` | nothing (gives the page keyboard focus) |
| `set_layout` | `layout: "single"\|"split2"\|"split3"` | nothing |
| `set_frames` | `frames: [{ id, x, y, w, h }]` (logical px, window coordinates) | nothing. Shows exactly these sessions in these rectangles and hides all others |

### History (shared tabs only)
| command | args | returns |
|---|---|---|
| `search_history` | `query`, `limit` (max 500) | `HistoryEntry[]`, newest first; empty `query` = most recent |
| `remove_history_entry` | `url` | nothing |
| `clear_history` | none | nothing (also deletes the file) |

### Settings and app
| command | args | returns |
|---|---|---|
| `get_settings` | none | `{ idle_unload_minutes, suspend_after_minutes, auto_lock_minutes, record_history, search_engine }` |
| `set_idle_unload` | `minutes` (0 = never) | nothing |
| `set_suspend_after` | `minutes` (0 = never) | nothing |
| `set_auto_lock` | `minutes` (0 = never) | nothing |
| `set_record_history` | `on` | nothing |
| `set_search_engine` | `engine: "duckduckgo"\|"google"\|"bing"\|"brave"` | nothing |
| `get_diagnostics` | none (works while locked) | `{ version, edition, data_dir, webview }` |
| `get_report` | none | text for "Copy diagnostics" |
| `open_path` | `target: "data"\|"logs"\|"downloads"` | nothing |

## Events (backend to UI)

| event | payload | meaning |
|---|---|---|
| `session-page` | `{ id, url, loading }` | a page started (`loading: true`) or finished loading |
| `session-title` | `{ id, title }` | the page's title changed |
| `session-flags` | `{ id, can_back, can_forward, playing_audio }` | back/forward availability and audio state |
| `session-error` | `{ id, reason }` | a page never finished loading (reason `timeout`); the UI should show its own error panel in that session's area |
| `shortcut` | `{ action }` (+ `index` for `select_tab`) | a shortcut pressed **inside a page**: `new_tab`, `focus_address`, `next_tab`, `prev_tab`, `lock`, `history`, `select_tab` |
| `download` | `{ name, ok }` | a download finished or failed |
| `vault-status` | `{ ok }` | saving logins failed (`false`) or recovered (`true`) |
| `auto-locked` | `{ warning }` | the app locked itself after being idle; show the lock screen |

## Types

```
Session      { id, title, url, isolation: "shared" | "isolated" }
Resolved     { kind: "navigate" | "search", url }     // url is the final address to load
HistoryEntry { url, title, last_visit /* unix s */, visits }
Frame        { id, x, y, w, h }
```

## Errors

A rejected call is `{ code, message, retry_after_secs?, attempts_left? }`. Codes: `invalid_input`,
`wrong_secret` (with `attempts_left`), `locked_out` (with `retry_after_secs`), `not_configured`,
`already_configured`, `corrupt`, `locked`, `not_found`, `internal`. `message` is safe to show.

## Address bar rules (the backend decides, the UI just passes text)

`claude.ai` opens `https://claude.ai`. `localhost:3000`, IP addresses and `*.local` open over `http`.
Full `http(s)://` addresses pass through. Anything else is a search with the chosen engine.
`javascript:`, `file:`, `data:`, `about:` and similar are refused with `invalid_input`.
