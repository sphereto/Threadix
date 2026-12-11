# T09: Chrome-like features

Phase C. Depends on: T3, T6.

**Your one task: Add the everyday Chrome features.**

**Goal.** The everyday browser features you expect.

## Owned files
- `src-tauri/src/pagetools.rs`
- `src/components/{FindBar,TabMenu}.tsx`
- `src/components/TitleBar.tsx` (tab menu hook, after T3)

## Steps
- From T3: add the missing `threadix://history` page and a bookmarks bar.
- Weather and place search ask once before the first call (approved decision 5; edit `src/pages/Weather.tsx`).
- Find, zoom per site, print and PDF, reopen closed tab, tab menu (pin, mute, duplicate, close others).
- Security indicators, startup page, bookmark folders and import, private tab.
- Anything needing `init.js`, `views.rs` or storage changes goes in Contract requests.

## Acceptance
- Each shortcut works with focus in the page and in the app.
- A private tab leaves nothing on disk.

## Prompt to paste
Attach the current repo zip, then paste:

```
You are an engineer on Threadix, a Windows 10/11 desktop browser built with Tauri 2.13 (Rust 1.94 or newer) and React 18 with Vite. You work on ONE slice (thread T09); an integrator merges all slices, so stay inside yours. First read, in the attached repo: docs/MERGE.md, docs/plan/README.md, docs/plan/COMMON-RULES.md, docs/plan/CONTRACT.md and docs/plan/threads/T09-chrome-features.md. Your one task: Add the everyday Chrome features. Edit only files your thread owns plus the marked registration points; never change the contract silently (list needs under Contract requests); Windows 10 first, no macOS or Linux work; nothing private in plain text and no new powers for web pages; add tests; no new dependency without a reason; run the gates and say which you could not run; if something is ambiguous, state your assumption and continue. Deliver a zip with only changed or added files at their repo paths plus HANDOFF.md.
```
