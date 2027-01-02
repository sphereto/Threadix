# Contract

**Status: approved.** Threads build against this. Only the integrator changes it.

## Conventions
Commands are snake_case `area_verb`. JavaScript arguments and returned fields are camelCase. Events are `area://name`,
sent to the `ui` webview (and `overlay` where noted). Errors are a readable string. While locked, every command except
`security_*`, `app_ready`, `app_info`, `win_*` and `app_quit` fails with `"locked"`.

Closing the window sends `app://closing`. The interface answers `app_closing { asking: true }` within 1.5 s (without an
answer the window just closes), looks for unsaved work, then calls `app_quit`, or `app_closing { asking: false }` to stay.

## Existing (M1), unchanged unless a section below says so
Commands: `view_create layout navigate reload stop history close close_prefix focus devtools print eval`, `ui_focus`,
`overlay_open ready close`, `downloads_list`, `download_open reveal remove`, `downloads_clear open_folder`,
`settings_get patch`, `kv_get set`, `app_ready info stats quit`, `win_minimize toggle_maximize close is_maximized`,
`open_external`, and from web pages only `content_report`, `content_shortcut`, `content_scroll`.
Events: `view://load navigated title new-window shortcut`, `download://update removed`, `overlay://show closed refocus`, `win://focus`.

## Security (T2)
| command | args | returns |
|---|---|---|
| `security_status` | | `{configured, unlocked, kind, failedAttempts, retryAfterSecs}`; `kind` is `"pin"`, `"passphrase"` or null |
| `security_setup` | `{secret}` | status |
| `security_unlock` | `{secret}` | status |
| `security_lock` | | |
| `security_change_secret` | `{old, new}` | |

Event `security://locked {reason: "user" | "idle"}` (also to `overlay`).

## Workspace (T6)
```ts
type Tab = { id: string; url: string; title: string }
type Isolated = { id: string; name: string; url: string; color: string | null; profileId: string }
type Profile = { id: string; name: string }   // a group of isolated sessions; one is on the toolbar at a time
type Workspace = {
  tabs: Tab[]; activeTab: string | null;
  isolated: Isolated[];             // every profile's sessions
  profiles: Profile[];              // at least one
  activeProfile: string;
  panes: string[];                  // open sessions of the active profile, left to right
  weights: Record<string, number>;  // key "tab" (the active tab's page) or an open session's id; only ratios matter
}
```
Limits: 60 tabs, 8 profiles, 12 sessions per profile, 6 open panes. Ids (tabs, sessions, profiles) are 1 to 15 ASCII letters or digits. Internal pages are `threadix://newtab|settings|downloads|history`.

Commands: `ws_get`, `tab_open {input, activate, after?}` (`after`: the opener's tab id; the new tab goes right after it, otherwise at the end), `tab_close {id}`, `tab_activate {id}`, `tab_move {id, to}`,
`tab_update {id, url?, title?}`, `isolated_add {name, input, color?}`, `isolated_edit {id, edit:{name?,url?,color?}}`,
`isolated_remove {id}`, `isolated_move {id, to}`, `pane_toggle {id}`, `pane_weights_set {weights}`, `profile_add {name}`, `profile_rename {id, name}`,
`profile_remove {id}`, `profile_switch {id}`.
Every one returns the whole `Workspace`.

**Rules.** Tabs and sessions are never shown together: `panes` empty means the active tab is shown, otherwise only the open
sessions are. `tab_activate` and `tab_open {activate: true}` set `panes` to `[]`. `profile_add` (which also switches to the
new profile) and `profile_switch` set `panes` to `[]`: a profile always starts with its sessions closed. `isolated_add`
adds to the active profile; `isolated_move`'s `to` counts among that profile's sessions. `profile_remove` removes the
profile's sessions and refuses the last profile. Only sessions of the active profile can be in `panes`. `weights` keys are the
open sessions' ids, plus `"tab"` for the active tab's page; the backend drops any other key and cleans the values (NaN
dropped, tiny weights lifted so a pane never vanishes). The backend does not emit `ws://changed` yet: nothing changes the
workspace behind the interface's back. Event name stays reserved.
`input` is address-bar text, resolved by the backend.

**Views.** `view_create` gets `args.profile: "shared" | "isolated:<id>"`. Labels: `tab-<tabId>` (shared),
`pane-iso-<id>` (isolated). Per-tab panes (`pane-<tabId>-<paneId>`) are gone and refused. The label decides the profile;
`args.profile` is only cross-checked, so a session's page can never be created in the shared profile by leaving it out.
An isolated page is created only for a session that exists in the workspace ("That session no longer exists" otherwise),
and only if the engine can give it its own profile (WebView2 runtime 101 or newer, Windows); otherwise `view_create`
fails and no page is made. `view_create` for a page that already exists is not an error: it puts that page where
`args` says, shown or hidden (the interface asks again after it restarts and believes the page is new).

**Migration.** The M1 interface keeps its state in `kv` key `app`. T6 imports tabs from it once into the workspace.

The Workspace commands are answered by Rust (T6). `src/lib/ws-local.ts` is deleted; `mock.ts` keeps a browser-only stand-in
so `npm run dev` and the UI tests still work.

Clarifications (T5): while locked these commands fail with `"locked"` (the gate already refuses them first).
Settings gain `forgetLoginsOnExit` (default false). `vault://status {ok}` is also emitted by storage: `false` when a
save fails, `true` when saving works again. `kv` values keep the old limits (16 MB each); a download that starts while
locked is refused.

## Storage (T5)
No change the interface can see: `settings_*`, `kv_*` and download commands keep their shapes.

## Power and resilience (T7)
Settings gain `autoLockMinutes` (default 30, 0 = never), `lockWaitMinutes` (default 5, 0 = lock at once), `suspendAfterMinutes` (default 10, 0 = never), `unloadAfterMinutes` (default 60, 0 = never), and `diagLogKilobytes` (default 64, 0 = no log, range 0 to 4096; default in `src/diag-defaults.json`).
These are defaults only (confirmed by the user 2026-12-12). Every one is a user setting: nothing in Rust or the interface may hard-code a
timeout. Defaults live in one place (the settings defaults), values are read from settings at the moment they are used, and a change
applies at once without a restart. Valid range 0 to 1440 minutes; an unload value below the suspend value (both non-zero) is
raised to the suspend value. Settings page "Power" (T7) edits the three times and the wait; "Diagnostics" edits the log size.
They apply to hidden pages: tabs behind the shown one and sessions that are closed. "Unload" frees the page from memory (its logins stay); it loads again when shown.
Event `view://unloaded {label}`: the backend closed a hidden page; the interface creates it again when it is next shown.
Events: `view://error {label, reason}` (stuck page), `view://crashed {label}` (renderer died; reloaded once automatically),
`vault://status {ok}`, `storage://drive {present}` (portable data folder gone or back). Command `view_retry {label}`
makes a failed page afresh. Command `diag_report` returns a text report with no URLs, titles or secrets.

**Failed saves and the lock.** `lockWaitMinutes` is how long the idle lock waits while a save is failing (a drive pulled out,
a full disk) before locking anyway; it retries the save every second meanwhile. Locking yourself, and quitting, are never
delayed. A lock always drops the key and empties memory. If it had to discard changes the disk refused, the backend leaves a
note (shown in the diagnostics) and emits `storage://lost {}` after the next unlock; the interface shows a message until it is dismissed.

**Page hardening (T8, part 1).** Each page view gets a random secret when it is created (written into its script, kept in a closure
no page script can read). `content_report`, `content_shortcut` and `content_scroll` take it as an extra argument `token` and refuse
(quietly, with no error) a call without the right one for that view. Windows the page asks for: plain links and `window.open()`
become tabs; a window opened with a size, or whose address is a known sign-in step (`navigation.rs`), stays a popup. On lock, pages
whose developer tools this app opened are closed (the interface makes them again on unlock, as after an unload) and each page closes
the popups it opened.

**Site permissions (T8, part 2).** Kinds are `camera`, `microphone`, `geolocation`, `notifications`, `clipboard` (reading), `autoplay`;
anything else the engine asks for is refused. A request is decided from the choice remembered for the site (its origin:
scheme, host and port), then the built-in rule: autoplay is allowed; the others are refused on sites that are not https (this
computer's own address excepted) and otherwise asked about. `permission://request {id, label, origin, kind}` is emitted for a
question; the interface answers with `permission_respond {id, decision, remember}`, where `remember` is false for "not now".
`permission://closed {id}` ends a question without an answer (the page left or was closed, or the app locked: the request is
denied that once). At most 8 questions wait at once; more are denied. `site_settings_get` returns `[{origin, kind, decision}]`
(`"allow"` or `"deny"`); `site_settings_set {origin, kind, decision}` takes `"allow"`, `"deny"` or `"ask"` (forget the choice);
`site_settings_reset {origin?}` forgets one site or all. The choices are kept in the encrypted state under the key
`sitePermissions`, up to 300 sites. On Windows the question is held with the engine's own deferral, so the page waits for it.

**Tracker blocking at the network (T8, part 3).** Requests a page makes to a host on `src-tauri/scripts/trackers.txt` (and its
subdomains) are stopped by the engine when the setting `blockTrackers` is on and the host is not the page's own site. Never
stopped: page loads themselves, pages on sign-in and challenge hosts, AI panes. The same list feeds the page script's own
blocking. `view://blocked {label, count}` tells the interface how many were stopped (at most once a second per page, and once more
when the page finishes loading); it adds to the usage count like `blocked` in a report.

**Interface restarts.** When the interface reloads after a crash the backend hides every page first; the interface places the
pages it wants again. **Portable mode** keeps the window's place in `ThreadixData/window.json` and opens it on a connected
screen. The engine's working files are deleted when Threadix quits; after a crash they stay until the next start.

## Hardening (T8)
The three `content_*` commands gain a per-view `token` argument. Event `permission://request {id, label, origin, kind}`.
Commands `permission_respond {id, decision: "allow" | "deny", remember}`, `site_settings_get`,
`site_settings_set {origin, kind, decision}`, `site_settings_reset {origin?}`.

## Site data (T10)
`site_data_list`, `site_data_clear {origin?, range: "hour" | "day" | "week" | "all"}`.

Clarifications (T10): `site_data_list` returns `{origin, jar, localItems, databases, skipped: string[], bytes, cookies,
updatedAt}[]` (`jar` is `"@shared"` or a session id; no keys or values ever reach the interface). `range` selects the
sites whose storage or cookies changed in that time, and each is cleared whole. `origin` clears that site in every jar.

## Chrome-like (T9)
Part 1 adds settings `recordHistory`, `bookmarksBar`, `weatherOk`, page `threadix://history` and shortcuts `page.history`, `bookmarks.toggle`.
Part 2 adds `view_mute(label, muted)`, setting `zoom`, tab fields `pinned` and `muted`, shortcuts `zoom.in/out/reset`. T9 proposes them as Contract requests before building the Rust side.
Part 3 adds setting `startUrl`, startup value `page`, `Bookmark.folder`, settings section `bookmarks`, shortcut `page.find` (app focus only).

T9 part 4: `tab_open` takes `private?`. Private tab ids start with `p`; they are never saved.
UI stage 1: event `view://context-menu`, command `context_menu_choose(label, command)`.
UI stage 2: event `view://page-dialog`, command `page_dialog_answer(id, ok, text, secret)`. Mail and phone links ask first.
UI stage 3: event `view://load-error` (tabs only). Certificate errors cancel the load, with no way past.
UI stage 4: event `view://find`, command `view_find(label, term, step)`; page Ctrl+F opens our bar. The app view uses our context menu.
Monitoring: files in `<data>/diagnostics/` (events-DATE.jsonl, session.json). Commands `monitor_log`, `monitor_configure`, `monitor_status`, `monitor_open_folder`, `monitor_clear`.
