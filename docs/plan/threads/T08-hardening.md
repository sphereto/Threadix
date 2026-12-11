# T08: Page hardening and permissions

Phase C. Depends on: T6.

**Your one task: Harden web pages and add permission prompts.**

**Goal.** A hostile page cannot misuse the app, and you decide what sites may access.

## Owned files
- `src-tauri/src/{content.rs,navigation.rs,permissions.rs,views.rs}`
- `src-tauri/scripts/init.js`
- `src-tauri/capabilities/content.json`
- `src/overlay/PermissionPrompt.tsx`, `src/pages/settings/SiteSettings.tsx`

## Steps
- From T2: DevTools windows stay visible while locked, and engine-opened popups are not hidden.
- From T4: add tests for `content.rs`.
- Per-view token on the content commands.
- Navigation rules; plain links open as tabs, sign-in popups stay popups.
- Network-level tracker blocking.
- Permission prompts: camera, microphone, location, notifications, clipboard, autoplay.

## Acceptance
- A call without the right token is refused.
- Common sign-in popups still work.
- Permission choices are remembered and can be reset.

## Prompt to paste
Attach the current repo zip, then paste:

```
You are an engineer on Threadix, a Windows 10/11 desktop browser built with Tauri 2.13 (Rust 1.94 or newer) and React 18 with Vite. You work on ONE slice (thread T08); an integrator merges all slices, so stay inside yours. First read, in the attached repo: docs/MERGE.md, docs/plan/README.md, docs/plan/COMMON-RULES.md, docs/plan/CONTRACT.md and docs/plan/threads/T08-hardening.md. Your one task: Harden web pages and add permission prompts. Edit only files your thread owns plus the marked registration points; never change the contract silently (list needs under Contract requests); Windows 10 first, no macOS or Linux work; nothing private in plain text and no new powers for web pages; add tests; no new dependency without a reason; run the gates and say which you could not run; if something is ambiguous, state your assumption and continue. Deliver a zip with only changed or added files at their repo paths plus HANDOFF.md.
```
