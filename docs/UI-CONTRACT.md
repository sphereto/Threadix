# UI contract

Everything the interface can ask of the backend, and everything the backend tells the interface.
The UI never touches files, webviews or secrets directly. It calls these commands and listens to
these events, nothing else. `scripts/check-contract.mjs` (run in CI) fails if this page, `src/lib/api.ts`
and the Rust commands disagree, so update all three together.

How to call: `invoke("command_name", { arg: value })` with the **exact argument names below**
(`src/lib/api.ts` wraps this). Multi-word arguments are **camelCase from JavaScript** (Tauri converts them): the
Rust argument `chrome_height` is `chromeHeight` in the call. A failed call rejects with an `ApiError` (see Errors).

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

### Workspace: tabs, isolated sessions, panes

The new model (layout A, see `docs/LAYOUT.md`). Every call below that changes things returns the whole
new `Workspace`, so replace your copy instead of patching it.

| command | args | returns |
|---|---|---|
| `workspace_get` | none | `Workspace` |
| `tab_open` | `input`, `activate` | `{ tab, workspace }`. `input` is raw address-bar text or a `threadix://` page (`newtab`, `settings`, `downloads`, `history`) |
| `tab_close` | `id` | `Workspace`. Closing the last tab leaves a new tab, never zero |
| `tab_activate` | `id` | `Workspace` |
| `tab_move` | `id`, `to` | `Workspace` |
| `isolated_add` | `name`, `input`, `color?` | `Workspace`. `input` must resolve to a site, not a search |
| `isolated_edit` | `id`, `edit: { name?, url?, color? }` | `Workspace` |
| `isolated_remove` | `id` | `Workspace`. Also deletes that session's saved logins and working data |
| `isolated_move` | `id`, `to` | `Workspace` |
| `pane_toggle` | `id` (an isolated session) | `Workspace`. Opens it as a pane or closes it; at most 6 panes |
| `pane_weights_set` | `weights: { [tab or session id]: number }` | nothing. Call after a divider drag (debounce it) |
| `state_get` | `key` | the stored JSON value or `null` |
| `state_set` | `key`, `value` | nothing. Encrypted. Keys `a-z 0-9 . _ -` up to 64 chars; values up to 256 KB, 2 MB total |
| `state_remove` | `key` | nothing |

`state_*` is where the interface keeps its own data (recent sites, shortcuts, bookmarks, preferences).
**Do not use the webview's localStorage for that**: it is plain text on the computer's disk and is not
wiped when Threadix locks.

### Popouts and window

A popout is a small webview that loads the interface at `#/popout/<kind>` and hangs below the toolbar. It is
the only thing that can draw above the native page views. It runs the same interface, so it may call every
command here. Only one is open at a time, and opening a page view closes it.

| command | args | returns |
|---|---|---|
| `popout_open` | `kind: "menu"\|"downloads"\|"settings"`, `chromeHeight?` (title bar + toolbar height, default 96) | nothing. Toggles: opens it, or closes it if already open |
| `popout_close` | `kind` | nothing. The popout calls this itself when it loses focus |
| `window_minimize` | none | nothing |
| `window_toggle_maximize` | none | nothing |
| `window_close` | none | nothing. Locks, wipes and exits, exactly like `lock_and_quit` |

The window uses Windows' own title bar until the setting `custom_titlebar` is on (the new interface turns it
on). With it on, mark your title bar with `data-tauri-drag-region`.

### Downloads

Files are always named by download `id`. The interface never passes a path, so it cannot ask the backend to open or
reveal an arbitrary file. Programs and scripts (`.exe`, `.msi`, `.bat`, `.ps1`, `.js`, `.lnk`, `.iso`, ...) are never
launched by `downloads_open`; it refuses with `invalid_input` and the interface should offer `downloads_reveal`.

| command | args | returns |
|---|---|---|
| `downloads_list` | none | `DownloadItem[]`, newest first |
| `downloads_clear` | none | nothing. Forgets finished and failed entries; files are untouched |
| `downloads_remove` | `id` | nothing |
| `downloads_reveal` | `id` | nothing. Shows the file in Explorer |
| `downloads_open` | `id` | nothing. Opens with the usual program (not for programs) |
| `downloads_open_folder` | none | nothing |

### Stats and focus time

| command | args | returns |
|---|---|---|
| `get_stats` | none | `{ trackersBlocked, uptimeSecs, memoryMb, version, downloadDir }` |
| `focus_tick` | `day` (`YYYY-MM-DD`, the user's own date) | `{ [day]: minutes }`. Call once a minute while the window has focus |
| `focus_get` | none | `{ [day]: minutes }` for the last 60 days |

### Legacy sessions (removed when the new interface is merged)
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
| `downloads-changed` | `DownloadItem[]` | the downloads list changed (also sent to the downloads popout) |
| `auto-locked` | `{ warning }` | the app locked itself after being idle; show the lock screen |

## Types

```
Workspace       { version, isolated: IsolatedSession[], tabs: Tab[], active_tab, panes: string[], weights }
Tab             { id, url, title }                 // shared profile; url may be a threadix:// page
IsolatedSession { id, name, url, color: "#rrggbb" | null }  // own profile, shown as a toolbar chip
```


```
Session      { id, title, url, isolation: "shared" | "isolated" }
Resolved     { kind: "navigate" | "search", url }     // url is the final address to load
DownloadItem  { id, url, fileName, host, path, state: "downloading" | "done" | "failed", size, startedAt /* ms */ }
HistoryEntry { url, title, last_visit /* unix s */, visits }
Frame        { id, x, y, w, h }
```

Note: downloads and stats use **camelCase** field names (they match the interface that was designed first);
everything else is snake_case. The merge adapter in the interface maps between them in one place.

## Errors

A rejected call is `{ code, message, retry_after_secs?, attempts_left? }`. Codes: `invalid_input`,
`wrong_secret` (with `attempts_left`), `locked_out` (with `retry_after_secs`), `not_configured`,
`already_configured`, `corrupt`, `locked`, `not_found`, `internal`. `message` is safe to show.

## Address bar rules (the backend decides, the UI just passes text)

`claude.ai` opens `https://claude.ai`. `localhost:3000`, IP addresses and `*.local` open over `http`.
Full `http(s)://` addresses pass through. Anything else is a search with the chosen engine.
`javascript:`, `file:`, `data:`, `about:` and similar are refused with `invalid_input`.
