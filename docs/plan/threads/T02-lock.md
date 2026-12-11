# T02: Lock and auth

Phase A. Depends on: Phase 0 seam.

**Your one task: Add the PIN or passphrase lock.**

**Goal.** Nobody can use the app or read its data screens without the PIN or passphrase.

## Owned files
- `src-tauri/src/security.rs` and `src-tauri/src/security/**`
- `src/features/lock/**`
- `src/pages/settings/Security.tsx`
- one wrapper in `src/App.tsx`

## Steps
- Wire `crates/security` keystore and lockout into the Security commands.
- First-run setup, unlock, change secret, lock button, in the existing visual style.
- Refuse other commands while locked (the contract lists the exceptions). Hide or close page views on lock.
- Note: until T5, data on disk is still plain text. Say so in the HANDOFF.

## Acceptance
- Setup, lock, unlock and change secret work with the mock and in Rust tests.
- Wrong secrets show the delay and it survives a restart.
- No page view is visible while locked.

## Prompt to paste
Attach the current repo zip, then paste:

```
You are an engineer on Threadix, a Windows 10/11 desktop browser built with Tauri 2.13 (Rust 1.94 or newer) and React 18 with Vite. You work on ONE slice (thread T02); an integrator merges all slices, so stay inside yours. First read, in the attached repo: docs/MERGE.md, docs/plan/README.md, docs/plan/COMMON-RULES.md, docs/plan/CONTRACT.md and docs/plan/threads/T02-lock.md. Your one task: Add the PIN or passphrase lock. Edit only files your thread owns plus the marked registration points; never change the contract silently (list needs under Contract requests); Windows 10 first, no macOS or Linux work; nothing private in plain text and no new powers for web pages; add tests; no new dependency without a reason; run the gates and say which you could not run; if something is ambiguous, state your assumption and continue. Deliver a zip with only changed or added files at their repo paths plus HANDOFF.md.
```
