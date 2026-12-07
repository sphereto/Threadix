# Threadix

A fast, private browser for Windows with a multi-pane AI workstation: web tabs plus assistants side by side.
A PIN or passphrase lock and encrypted storage are being merged in (see below).

By [Sphereto](https://github.com/Sphereto) · [github.com/Sphereto/Threadix](https://github.com/Sphereto/Threadix)

> **Early development: milestone M1.** This build is the browser, unchanged, inside the project that holds the
> security core. **There is no lock screen yet and nothing is encrypted yet.** In portable mode your logins live
> unencrypted in `ThreadixData/` beside the exe, so do not use it for anything sensitive on a drive you could
> lose. See [`docs/MERGE.md`](docs/MERGE.md) for the plan and what comes next.

## Try the latest build

Every push to `main` and every pull request builds a portable app: open the run in the **Actions** tab (the
*Test build* workflow), download the **threadix-portable-N** artifact, unzip it and run `Threadix.exe`.
Artifacts are kept for 14 days. Installer and release packaging are in the *Build* and *Release* workflows.

Portable mode is switched on by the `portable.txt` file beside the exe: all data then stays in `ThreadixData/`
next to it, so the folder can live on a flash drive.

## Usage

1. Start Threadix. Open pages in tabs: type an address or a search into the address bar and press Enter.
2. Open the **AI workstation** to put several assistants side by side, drag the dividers to resize them, and send
   one prompt to all of them at once.
3. Downloads, bookmarks, history and settings are in the menu and popouts under the toolbar.
4. Shortcuts that also work while a page has focus: Ctrl+T new tab, Ctrl+W close tab, Ctrl+L address bar,
   Ctrl+Tab next tab, Ctrl+1 to 9 jump to a tab. F12 opens developer tools.

## Develop

Rust 1.94+, Node 22, and the WebView2 Runtime.

```
npm ci
npm run app          # run the desktop app (tauri dev)
npm run dev          # the interface alone in a browser, with a mock backend
npm run typecheck && cargo test --workspace
```

Build both packages locally (Windows): `npm run tauri -- build --bundles nsis`, then
`pwsh scripts/package-portable.ps1 -Version 0.1.0`.

## Project layout

| | |
|---|---|
| `src/` | the interface (React) |
| `src-tauri/` | the desktop shell: native page views, overlay, downloads, injected page script |
| `crates/storage`, `crates/security` | the security core: lock, encryption, workspace and history models (tested, being wired in) |
| `docs/` | [`MERGE.md`](docs/MERGE.md) (start here), [`UI-CONTRACT.md`](docs/UI-CONTRACT.md), [`LAYOUT.md`](docs/LAYOUT.md), [`TEST-PLAN.md`](docs/TEST-PLAN.md), [`BROWSER-NOTES.md`](docs/BROWSER-NOTES.md) |

## License

MIT, see `LICENSE`. Threadix began as a rewrite of the MIT-licensed Streamline; the original copyright notice is kept.
