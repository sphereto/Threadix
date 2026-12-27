# Threadix

A fast, private browser for Windows with a multi-pane AI workstation: web tabs plus assistants side by side.
An optional PIN or passphrase locks it and encrypts its data.

By [Sphereto](https://github.com/Sphereto) · [github.com/Sphereto/Threadix](https://github.com/Sphereto/Threadix)

> **Early development.** Much of the Windows-specific code has not yet been tried on a real PC, so back up
> your data folder before updating.
>
> * **Sign-ins stay on disk.** Quitting and locking do not clear them. The web engine encrypts cookies for your
>   Windows account, so a portable copy used on another PC is most likely signed out.
> * **The password is optional** (Settings). Without one, Threadix opens straight away and its own data is not
>   protected: the key is stored beside it. With one, history, bookmarks, tabs and settings are encrypted.

## Try the latest build

Every push to `main` and every pull request builds an installer and a portable app (only the installed one can be your default browser): open the run in the **Actions** tab (the
*CI* workflow), download the **threadix-portable-N** artifact, unzip it and run `Threadix.exe`.
It is built with a quicker, less optimised profile than a release, and is there even if a later test fails.
Artifacts are kept for 14 days. Release packaging is in the *Build* and *Release* workflows.

Portable mode is switched on by the `portable.txt` file beside the exe: all data then stays in `ThreadixData/`
next to it, so the folder can live on a flash drive.

## Usage

1. Start Threadix. Open pages in tabs: type an address or a search into the address bar and press Enter
   (Ctrl+Enter for a new tab). Google suggestions can be turned off in Settings; what you type is sent to Google while
   they are on.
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
