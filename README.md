# Threadix

By [Sphereto](https://github.com/Sphereto) · [github.com/Sphereto/Threadix](https://github.com/Sphereto/Threadix)

A portable, PIN- or passphrase-locked workspace for AI chats and web apps. Each session is
isolated, logins are kept encrypted, and everything can live on a flash drive. **Windows 10 and 11.**

> Early development. The core (security, storage) is tested; the app shell has not yet had its
> first run on real Windows hardware.

## Download

Releases will provide two builds:

- **Installer** (`Threadix_x.y.z_x64-setup.exe`): installs per user, data in `%APPDATA%\Threadix`.
- **Portable** (`Threadix-x.y.z-portable-win-x64.zip`): unzip anywhere, data stays beside the exe.

Both need the Microsoft Edge WebView2 Runtime (included with up-to-date Windows 10/11; the installer
fetches it if missing).

## Try the latest build

Every push to `main` and every pull request builds a portable app: open the run in the **Actions** tab (the
*Test build* workflow), download the **threadix-portable-N** artifact, unzip it and run `Threadix.exe`.
Artifacts are kept for 14 days. Installer and release packaging are in the *Build* and *Release* workflows.

## Usage

1. Start Threadix. On first run, choose a 6-digit PIN or a passphrase (12+ characters is stronger).
2. Press **+**, choose **Shared** (like tabs in one browser: shared logins, cache and history) or **Isolated**
   (its own logins and storage, for a second account), type an address such as `https://claude.ai`, and press
   Enter. Logins are kept encrypted on disk.
3. Use the **1 / 2 / 3** buttons to show sessions side by side. **Lock** closes sessions and wipes
   their working data from the computer; **Quit** does the same and exits.

## Develop

Rust 1.89+, Node 22, WebView2 Runtime.

```
npm ci
npm test && cargo test --workspace
npm run tauri -- dev
```

Build both packages locally (Windows):

```
npm run tauri -- build --bundles nsis
pwsh scripts/package-portable.ps1 -Version 0.1.0
```

See `docs/ARCHITECTURE.md`, `docs/V1-SCOPE.md` and the first-run checklist in `docs/TEST-PLAN.md`.

## License

MIT, see `LICENSE`. Threadix began as a rewrite of the MIT-licensed Streamline; the original copyright notice is kept.
