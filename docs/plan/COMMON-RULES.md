# Common rules for every thread

## Rules
1. Edit only the files your thread owns, plus marked lines in the registration points below.
2. Never change `CONTRACT.md` shapes silently. Write the need under **Contract requests** in your HANDOFF.md and build the closest compatible version.
3. Windows 10 first. No macOS or Linux work.
4. Nothing private in plain text. Web pages get no new commands or powers.
5. Add tests for the logic you add.
6. No new dependency unless necessary; say why.
7. If something is ambiguous, state your assumption in HANDOFF.md and carry on.

## Registration points (any thread, marked sections only, set up in Phase 0)
`src-tauri/src/lib.rs`, `src-tauri/build.rs` (`COMMANDS`), `src-tauri/capabilities/ui.json`, `src/lib/mock.ts`,
`src/pages/settings/index.ts`, `src/types.ts` (new settings fields), a mount line in `src/App.tsx` for a new panel or prompt, and your own section of `CONTRACT.md` (clarifications only).

## Gates before delivery
`cargo fmt --check`, `cargo clippy` with warnings denied, `cargo test`, `npm run typecheck`, `npm run build`,
`node scripts/check-contract.mjs`, `node scripts/check-filenames.mjs`. Say which ones you ran. If you could not run one, say so.
Windows-only code is marked `// WINDOWS-ONLY`; CI is its first compile.

## Delivery
A zip with only the changed or added files at their repo paths, plus `HANDOFF.md`: what changed, how it was
tested (and what was not), deviations from the contract, Contract requests, assumptions, follow-ups.
List any deleted files there too.

## Done means
The thread file's acceptance list passes, gates pass, and the HANDOFF says plainly what has never run on Windows.

## Lessons learned
- Windows ignores letter case: never have `Toast.tsx` beside `toast.ts`. `node scripts/check-filenames.mjs` checks it.
- JavaScript passes multi-word Tauri arguments in camelCase for Rust snake_case parameters.
- Never call a webview getter inside that webview's own callback (deadlock risk); never read cookies on the main thread.
- Creating a webview from a sync command deadlocks on Windows: keep `view_create` async.
- Take care when closing a webview from inside one of its callbacks.
- Code inside an `unsafe` block is already unsafe, including closures (clippy `unused_unsafe`).
- The Tauri crate and npm packages must share major.minor.
