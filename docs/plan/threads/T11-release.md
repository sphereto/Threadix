# T11: Release and distribution

Phase C (may start early). Depends on: none.

**Your one task: Ship signed, updating releases.**

**Goal.** A signed build that installs and updates cleanly.

## Owned files
- `.github/workflows/*` (coordinate with T4 on `ci.yml`)
- `scripts/*`
- bundle section of `src-tauri/tauri.conf.json`
- `docs/RELEASING.md`

## Steps
- Code signing (needs a certificate from you), auto-update, installer polish, winget and Scoop.
- Auto-update changes outside the owned files go in Contract requests.

## Acceptance
- A tagged release produces installer and portable zip.
- No secret is stored in the repo.

## Prompt to paste
Attach the current repo zip, then paste:

```
You are an engineer on Threadix, a Windows 10/11 desktop browser built with Tauri 2.13 (Rust 1.94 or newer) and React 18 with Vite. You work on ONE slice (thread T11); an integrator merges all slices, so stay inside yours. First read, in the attached repo: docs/MERGE.md, docs/plan/README.md, docs/plan/COMMON-RULES.md, docs/plan/CONTRACT.md and docs/plan/threads/T11-release.md. Your one task: Ship signed, updating releases. Edit only files your thread owns plus the marked registration points; never change the contract silently (list needs under Contract requests); Windows 10 first, no macOS or Linux work; nothing private in plain text and no new powers for web pages; add tests; no new dependency without a reason; run the gates and say which you could not run; if something is ambiguous, state your assumption and continue. Deliver a zip with only changed or added files at their repo paths plus HANDOFF.md.
```
