# T05: Encrypted storage

Phase B. Depends on: T2.

**Your one task: Encrypt everything private on disk.**

**Goal.** Everything private is encrypted at rest and working data is wiped on lock.

## Owned files
- `src-tauri/src/{store.rs,persist.rs,vault.rs}`
- `crates/**`
- storage part of `src-tauri/src/downloads.rs`

## Steps
- From T4: fix the three ignored `sanitize` tests in `downloads.rs`; a damaged `settings.json` or `downloads.json` must not be silently overwritten.
- From T4, check first: in portable mode run as administrator, WebView2 may ignore the folder override and put logins in the PC's profile. Set the data folder in code.
- From T2: if data moves, move `config.json` too.
- Encrypted stores for settings, tabs, history, bookmarks, downloads list, recents, focus time; same command shapes.
- Import the old plain JSON once, then delete it.
- Wipe cache and local storage on lock and exit; save and restore cookies (shared jar and one per isolated session).
- "Forget saved logins on exit" setting. Port from `reference/legacy-shell/`.

## Acceptance
- After lock, no private plain-text file remains in the data folder.
- A damaged main file recovers from its backup.
- Migration is tested.

## Prompt to paste
Attach the current repo zip, then paste:

```
You are an engineer on Threadix, a Windows 10/11 desktop browser built with Tauri 2.13 (Rust 1.94 or newer) and React 18 with Vite. You work on ONE slice (thread T05); an integrator merges all slices, so stay inside yours. First read, in the attached repo: docs/MERGE.md, docs/plan/README.md, docs/plan/COMMON-RULES.md, docs/plan/CONTRACT.md and docs/plan/threads/T05-storage.md. Your one task: Encrypt everything private on disk. Edit only files your thread owns plus the marked registration points; never change the contract silently (list needs under Contract requests); Windows 10 first, no macOS or Linux work; nothing private in plain text and no new powers for web pages; add tests; no new dependency without a reason; run the gates and say which you could not run; if something is ambiguous, state your assumption and continue. Deliver a zip with only changed or added files at their repo paths plus HANDOFF.md.
```
