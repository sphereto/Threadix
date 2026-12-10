# Contract

**Status: approved.** Threads build against this. Only the integrator changes it.

## Conventions
Commands are snake_case `area_verb`. JavaScript arguments and returned fields are camelCase. Events are `area://name`,
sent to the `ui` webview (and `overlay` where noted). Errors are a readable string. While locked, every command except
`security_*`, `app_ready`, `app_info`, `win_*` and `app_quit` fails with `"locked"`.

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
type Isolated = { id: string; name: string; url: string; color: string | null }
type Workspace = {
  tabs: Tab[]; activeTab: string | null;
  isolated: Isolated[];
  panes: string[];                  // open isolated ids, left to right after the tab page
  weights: Record<string, number>;  // key "tab" or an isolated id; only ratios matter
}
```
Limits (from `crates/storage`): 60 tabs, 12 isolated sessions, 6 open panes. Internal pages are `threadix://newtab|settings|downloads|history`.

Commands: `ws_get`, `tab_open {input, activate}`, `tab_close {id}`, `tab_activate {id}`, `tab_move {id, to}`,
`tab_update {id, url?, title?}`, `isolated_add {name, input, color?}`, `isolated_edit {id, edit:{name?,url?,color?}}`,
`isolated_remove {id}`, `isolated_move {id, to}`, `pane_toggle {id}`, `pane_weights_set {weights}`.
Every one returns the whole `Workspace`. Event `ws://changed Workspace` when the backend changes it itself.
`input` is address-bar text, resolved by the backend.

**Views.** `view_create` gets `args.profile: "shared" | "isolated:<id>"`. Labels: `tab-<tabId>` (shared),
`pane-iso-<id>` (isolated). Per-tab panes (`pane-<tabId>-<paneId>`) go away.

**Migration.** The M1 interface keeps its state in `kv` key `app`. T6 imports tabs from it once into the workspace.

Until T6, `src/lib/ws-local.ts` answers these commands inside the interface.

## Storage (T5)
No change the interface can see: `settings_*`, `kv_*` and download commands keep their shapes.

## Power and resilience (T7)
Settings gain `autoLockMinutes` (default 30, 0 = never), `suspendAfterMinutes` (default 10), `unloadAfterMinutes` (default 0 = never).
Events: `view://error {label, reason}` (stuck page), `view://crashed {label}` (renderer died; reloaded once automatically),
`vault://status {ok}`. Command `diag_report` returns a text report with no URLs, titles or secrets.

## Hardening (T8)
The three `content_*` commands gain a per-view `token` argument. Event `permission://request {id, label, origin, kind}`.
Commands `permission_respond {id, decision: "allow" | "deny", remember}`, `site_settings_get`,
`site_settings_set {origin, kind, decision}`, `site_settings_reset {origin?}`.

## Site data (T10)
`site_data_list`, `site_data_clear {origin?, range: "hour" | "day" | "week" | "all"}`.

## Chrome-like (T9)
No commands fixed yet. T9 proposes them as Contract requests before building the Rust side.
