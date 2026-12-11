# T10: Site data and local storage

Phase C. Depends on: T5, T6.

**Your one task: Keep and manage site local storage.**

**Goal.** Sites keep their local storage across a lock, and you can see and clear it.

## Owned files
- `src-tauri/src/sitedata.rs`
- `src/pages/settings/SiteData.tsx`

## Steps
- Clear browsing data with a time range; site data viewer.
- Encrypted snapshots of localStorage and IndexedDB, restored on unlock (no cache).
- First report what WebView2 allows and its limits, then build.

## Acceptance
- A site that stores its login in localStorage stays signed in after lock and unlock.
- Clearing removes both live data and snapshots.

## Prompt to paste
Attach the current repo zip, then paste:

```
You are an engineer on Threadix, a Windows 10/11 desktop browser built with Tauri 2.13 (Rust 1.94 or newer) and React 18 with Vite. You work on ONE slice (thread T10); an integrator merges all slices, so stay inside yours. First read, in the attached repo: docs/MERGE.md, docs/plan/README.md, docs/plan/COMMON-RULES.md, docs/plan/CONTRACT.md and docs/plan/threads/T10-site-data.md. Your one task: Keep and manage site local storage. Edit only files your thread owns plus the marked registration points; never change the contract silently (list needs under Contract requests); Windows 10 first, no macOS or Linux work; nothing private in plain text and no new powers for web pages; add tests; no new dependency without a reason; run the gates and say which you could not run; if something is ambiguous, state your assumption and continue. Deliver a zip with only changed or added files at their repo paths plus HANDOFF.md.
```
