# T06: Workspace backend and isolation

Phase B. Depends on: T3, T5.

**Your one task: Give each isolated session its own logins.**

**Goal.** Each isolated session really has its own logins, and the layout comes back after restart.

## Owned files
- `src-tauri/src/workspace.rs`
- `src-tauri/src/views.rs`
- `crates/storage/src/workspace.rs` (after T5 is merged)

## Steps
- Profiles: add `profiles`, `activeProfile` and `profileId` to `crates/storage/src/workspace.rs` and the five profile commands; follow the Rules in CONTRACT.md. Limits are 12 sessions per profile and 8 profiles. Keep migrating old saved workspaces (no profiles) into one "Profile 1".
- From T3: read `profile` in `view_create`; add `after: <tabId>` to `tab_open`; keep or retire the mirror of tabs into kv `app`.
- From T4: scroll sync in `content_scroll` would treat every `pane-iso-<id>` as one group. Fix it so sessions don't cross.
- Implement the Workspace commands, returning camelCase.
- Separate data folder per isolated session via `view_create` profile.
- Import M1 tabs from `kv` key `app`.
- Restore tabs, panes and widths after unlock.
- Saved logins (T5, see `docs/handoffs/T05.md`): right after an isolated session's page is created and before it loads, call `vault::restore_into(app, &webview, jar)`; when a session is deleted (and when its profile is removed) call `vault::forget_session(app, id)`. If shared tabs get an engine profile different from `ui`, restore them with `restore_into` too.
- Give every page you build the engine working folder: `if let Some(d) = crate::vault::work_dir() { builder = builder.data_directory(d.to_path_buf()); }`. You own `views.rs` (`view_create`). `overlay.rs` and the `ui` builder in `lib.rs` need the same line: make the `lib.rs` edit as a marked registration point, and list `overlay.rs` under Contract requests. Administrator runs ignore `WEBVIEW2_USER_DATA_FOLDER`, so all three must agree.
- Each isolated session must also get its own engine data folder under that working folder, so two sessions on one site hold two logins (this is the acceptance test). Describe what you did on the Windows side in HANDOFF.md.

## Acceptance
- Two isolated sessions on one site hold two different logins on Windows.
- Removing a session deletes its data.
- Limits are enforced and tested.

## Prompt to paste
Attach the current repo zip, then paste:

```
You are an engineer on Threadix, a Windows 10/11 desktop browser built with Tauri 2.13 (Rust 1.94 or newer) and React 18 with Vite. You work on ONE slice (thread T06); an integrator merges all slices, so stay inside yours. First read, in the attached repo: docs/MERGE.md, docs/plan/README.md, docs/plan/COMMON-RULES.md, docs/plan/CONTRACT.md and docs/plan/threads/T06-workspace.md. Your one task: Give each isolated session its own logins. Edit only files your thread owns plus the marked registration points; never change the contract silently (list needs under Contract requests); Windows 10 first, no macOS or Linux work; nothing private in plain text and no new powers for web pages; add tests; no new dependency without a reason; run the gates and say which you could not run; if something is ambiguous, state your assumption and continue. Deliver a zip with only changed or added files at their repo paths plus HANDOFF.md.
```
