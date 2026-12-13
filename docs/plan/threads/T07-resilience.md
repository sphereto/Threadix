# T07: Power and resilience

Phase B. Depends on: T5, T6.

**Your one task: Make the app lock when idle and recover from dead pages.**

**Goal.** It locks when you walk away, saves memory, and recovers when a page dies.

## Owned files
- `src-tauri/src/{power.rs,idle.rs,watchdog.rs,window_state.rs,single.rs,diag.rs}`
- a small crash-handler hook in `views.rs` (after T6 is merged)
- `src/pages/settings/Power.tsx`, `Diagnostics.tsx`
- `src/features/status/**` (error panel and banner)

## Steps
- Suspend and unload apply to hidden tabs and closed sessions. Defaults: suspend after 10 minutes, unload after 60 (0 = never). Unloading frees memory but keeps the logins.
- `diag_report` also includes the notes the vault and the workspace keep for it: `vault::take_notes` (T5) and `WorkspaceState::take_notes()` (T6, see `docs/handoffs/T06.md`). Nothing private goes in: no addresses, names or cookie values.
- No hard-coded timeouts (user rule): auto-lock, suspend and unload are all settings, defaults kept in one place, read at the moment of use so a change applies at once, range 0 to 1440, edited on the Power settings page. Add a test that changes each value and sees the new behaviour without a restart.
- Auto-lock when idle; low memory then suspend for hidden views.
- Stuck-page panel with retry; save-failed and drive-removed banner.
- WebView2 `ProcessFailed`: reload once, then show the panel.
- "Copy diagnostics" and a small log with no private data.
- Single instance per data folder; monitor-safe window position for portable mode.

## Acceptance
- Killing a page process on Windows recovers without restarting the app.
- Auto-lock fires at the set time.
- The diagnostics report contains no URLs.

## Prompt to paste
Attach the current repo zip, then paste:

```
You are an engineer on Threadix, a Windows 10/11 desktop browser built with Tauri 2.13 (Rust 1.94 or newer) and React 18 with Vite. You work on ONE slice (thread T07); an integrator merges all slices, so stay inside yours. First read, in the attached repo: docs/MERGE.md, docs/plan/README.md, docs/plan/COMMON-RULES.md, docs/plan/CONTRACT.md and docs/plan/threads/T07-resilience.md. Your one task: Make the app lock when idle and recover from dead pages. Edit only files your thread owns plus the marked registration points; never change the contract silently (list needs under Contract requests); Windows 10 first, no macOS or Linux work; nothing private in plain text and no new powers for web pages; add tests; no new dependency without a reason; run the gates and say which you could not run; if something is ambiguous, state your assumption and continue. Deliver a zip with only changed or added files at their repo paths plus HANDOFF.md.
```
