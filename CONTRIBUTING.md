# Contributing

Thanks for taking the time to contribute!

Threadix targets **Windows 10 and 11** only for now. Pull requests for other platforms are
welcome as discussion, but are not merged until Windows is solid.

## Getting set up

You need Rust (stable, 1.89 or newer), Node.js 22, and the Microsoft Edge WebView2 Runtime
(already on up-to-date Windows 10/11).

1. Fork the repository and clone your fork.
2. Install dependencies: `npm ci`
3. Run the tests to confirm everything works: `npm test` and `cargo test --workspace`
4. Start the app in development: `npm run tauri -- dev`

## Where things go

- `crates/storage`: file layout, atomic writes, settings. No encryption, no UI.
- `crates/security`: PIN/passphrase, key wrapping, lockout, encrypted vault. No UI.
- `src-tauri`: the Tauri shell. Commands stay thin; logic goes in services or the crates.
- `src`: the interface (Preact). Pure logic lives in plain `.ts` files with tests.

New logic should land in a crate or a pure function first, with a test. See `docs/ARCHITECTURE.md`.

## Making a change

1. Create a branch from `main`: `git checkout -b my-change`
2. Make your change and add or update tests.
3. Run the tests and linters locally.
4. Commit using clear messages (e.g. `fix: handle empty input`).
5. Open a pull request and fill in the template.

## Updating Tauri

The `tauri` crate and the `@tauri-apps/api` / `@tauri-apps/cli` npm packages must share the same
major.minor version, or `tauri build` refuses to run. To move to a new minor, update both together
(`cargo update -p tauri`, bump `package.json`, `npm install`) and run
`node scripts/check-tauri-versions.mjs`. CI runs that check on every pull request.

## Releasing

Maintainers: bump the version in `Cargo.toml` (`[workspace.package]`) and `package.json`, merge to
`main`, then go to **Actions > Release > Run workflow** and enter that version. CI runs first, then the
installer and portable zip are built and attached to a draft GitHub release. To try a build without
releasing, run **Actions > Build** and download the `threadix-windows` artifact.

## Reporting bugs and requesting features

Use the issue templates. Include steps to reproduce, what you expected, and what happened.
For security problems, see `SECURITY.md` instead.

## Code style

Formatting and linting are enforced in CI. Before pushing, run:

```
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
npm run typecheck
```
