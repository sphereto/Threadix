# T04: Tests and CI

Phase A. Depends on: none.

**Your one task: Put automated tests into CI.**

**Goal.** Regressions are caught before you have to find them by hand.

## Owned files
- `tests/**`
- test steps in `.github/workflows/ci.yml`
- `#[cfg(test)] mod x_tests;` lines and `*_tests.rs` files in `src-tauri/src`

## Steps
- Run `tests/ui_behaviour.py` and fix or report what fails; add it to CI.
- Rust unit tests for `store.rs`, `util.rs`, download and view-label logic.
- Windows smoke test: the exe starts, a window appears, no crash.
- Do not change product behaviour; report bugs instead.

## Acceptance
- CI runs UI and Rust tests.
- The HANDOFF lists every check that fails and why.

## Prompt to paste
Attach the current repo zip, then paste:

```
You are an engineer on Threadix, a Windows 10/11 desktop browser built with Tauri 2.13 (Rust 1.94 or newer) and React 18 with Vite. You work on ONE slice (thread T04); an integrator merges all slices, so stay inside yours. First read, in the attached repo: docs/MERGE.md, docs/plan/README.md, docs/plan/COMMON-RULES.md, docs/plan/CONTRACT.md and docs/plan/threads/T04-tests.md. Your one task: Put automated tests into CI. Edit only files your thread owns plus the marked registration points; never change the contract silently (list needs under Contract requests); Windows 10 first, no macOS or Linux work; nothing private in plain text and no new powers for web pages; add tests; no new dependency without a reason; run the gates and say which you could not run; if something is ambiguous, state your assumption and continue. Deliver a zip with only changed or added files at their repo paths plus HANDOFF.md.
```
