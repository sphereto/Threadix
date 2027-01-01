# Threadix

A fast, private desktop browser with a **multi-pane AI workstation** — built from your design mockups on
**Tauri 2 · Rust · React 18 · TypeScript · Vite · Zustand**.

Ask Claude, ChatGPT, Gemini (and Perplexity, Le Chat, DeepSeek, Grok, Copilot) the same question at once, side by
side, each in its own real, logged-in browser pane.

![AI workstation — real native webviews, one prompt broadcast to every pane](docs/screenshots/workstation.png)

<p>
  <img src="docs/screenshots/popout-live-download.png" width="49%" alt="Downloads popout with a live download">
  <img src="docs/screenshots/settings-popout-accent.png" width="49%" alt="Settings popout; accent change applied across windows">
</p>

*Screenshots are from the real Tauri app (Linux/WebKitGTK under a virtual display), not mockups.*

## Run it

Prerequisites: **Node 20+**, **Rust 1.94+** (`rustup update`), and the
[Tauri system dependencies](https://tauri.app/start/prerequisites/) (Windows: WebView2 — already on Windows 11;
Linux: `libwebkit2gtk-4.1-dev`; macOS: Xcode command-line tools).

```bash
npm install
npm run app          # = tauri dev   (hot-reloading UI + native shell)
npm run app:build    # = tauri build (installers in src-tauri/target/release/bundle)
```

UI-only development (no Rust, in any browser): `npm run dev`, then open `http://localhost:1420/?demo`.
A mock backend stands in for Rust and `?demo` loads sample data like the mockups. Native web views show as
placeholders in this mode.

Releases: see **CI, installers & portable builds** below.

## CI, installers & portable builds

Two workflows in `.github/workflows/`:

| Workflow | Runs on | Does |
|---|---|---|
| `ci.yml` | every push / PR | typecheck + build the UI, run the headless-Chromium behaviour tests (`tests/ui_behaviour.py`), `cargo check --locked` (+ advisory clippy) |
| `build.yml` | push to `main`, PRs, tags `v*`, manual | builds **installer + portable** for Windows, macOS (Apple Silicon + Intel) and Linux and uploads them as artifacts; on a `v*` tag also creates a **draft GitHub Release** with every file and `SHA256SUMS.txt` |

**Cut a release**

```bash
git tag v0.2.0 && git push --tags      # → build.yml stamps 0.2.0 into the app, builds, drafts the release
```

Open *Releases*, check the draft, press **Publish**. Pre-release tags like `v0.2.0-beta.1` are marked as pre-releases
(the Windows build then ships only the NSIS `.exe`, because MSI can't encode semver pre-release tags).
Non-tag builds: *Actions → build → run → Artifacts*. You can also run it manually with a custom version.

**What you get per platform**

| | Installer artifact | Portable artifact |
|---|---|---|
| Windows x64 | `Threadix_x.y.z_x64-setup.exe` (NSIS), `.msi` | `Threadix-x.y.z-windows-x64-portable.zip` |
| macOS (arm64 / x64) | `.dmg` | `Threadix-x.y.z-macos-<arch>-portable.zip` (the `.app`) |
| Linux x64 | `.deb`, `.rpm`, `.AppImage` | `Threadix-x.y.z-linux-x64-portable.tar.gz` (the `.AppImage` is also single-file portable) |

**Portable mode.** The portable zip contains a `portable.txt` next to the executable. While it exists, Threadix keeps
*everything* — settings, tabs, history, downloads list **and the web profile (cookies / logins)** — in a
`ThreadixData/` folder beside it, writes nothing to your user profile, and skips remembering window position. Copy the
folder to a USB stick and your logins come with you; delete `portable.txt` to go back to normal. (I verified on Linux that
data lands only in `ThreadixData/`.) Windows needs the WebView2 runtime (built into Windows 11, present on current
Windows 10). On macOS the web profile still follows the OS; the `.app` itself is already relocatable.

**Code signing (optional).** Without it Windows shows a SmartScreen warning and macOS Gatekeeper blocks the first launch
(right-click → Open, or `xattr -dr com.apple.quarantine Threadix.app`). To sign, add the repository secrets and
uncomment the matching `env:` lines in `build.yml`: macOS `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`,
`APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID`; Windows: see Tauri's
[signing guide](https://tauri.app/distribute/sign/windows/). Add `ubuntu-22.04-arm` to the matrix for Linux ARM builds.

> The workflows were linted with `actionlint`, and every piece they run (version stamping, `cargo check --locked`, the
> build, portable mode, the UI tests) was exercised locally — but I couldn't run GitHub's hosted runners, so expect to
> glance at the first run and fix any runner-specific hiccup.

## How it's built (and why)

**Every tab and AI pane is a real native child webview** (Tauri 2 multiwebview, `Window::add_child`). Sites like
claude.ai and chatgpt.com refuse to load in iframes, so this is the only approach that works — and it gives every
page its own process, cookies and logins that persist.

```
┌ main window (frameless) ───────────────────────────────────────────────┐
│ "ui" webview — React: title bar, tabs, toolbar, New Tab, Settings,     │
│                Downloads, workstation chrome, broadcast bar            │
│   ┌ tab-xxxx ────────────────┐  ← native webviews, positioned by Rust  │
│   │ real website             │    exactly over placeholder <div>s the  │
│   └──────────────────────────┘    React layout reserves               │
└────────────────────────────────────────────────────────────────────────┘
┌ overlay window (transparent, pre-created, hidden) ─ downloads/settings popouts, bookmark menu
```

| Concern | Approach |
|---|---|
| **Smooth layout** | React renders empty `NativeSlot`s; `state/native.ts` measures them and sends **one batched `view_layout` IPC per frame**, only for views that moved. Tab switches hide/show (never destroy), so they're instant and keep scroll/state. Views are created lazily — restored background tabs cost nothing. |
| **Popouts** | Native webviews always paint above DOM, so popouts are a **separate, pre-created transparent window** moved under the clicked button (your popout mockups are separate artboards for exactly this reason). They close on blur like native menus. |
| **Omnibox suggestions** | Drawn in the UI; while open, native views are hidden behind a scrim (Arc-style). |
| **Page → UI info** | Titles/downloads/new-window/page-load come from native hooks. Favicon, back/forward state, forwarded keyboard shortcuts, blocked-tracker counts and scroll position come from a small injected script (`src-tauri/scripts/init.js`). The address bar shows the URL **Rust reads from the webview**, never one the page reports. |
| **Security** | Web pages can call exactly **3 commands** (`content_report`, `content_shortcut`, `content_scroll`), each validated and rate-limited (`capabilities/content.json`). All other commands are local-UI-only (`capabilities/ui.json`). Every command is an explicit permission in `build.rs`. |
| **Your data** | Tabs, bookmarks, history, settings are Rust-owned JSON files in the app config dir — so *Clear data on exit* can never wipe them. |
| **Downloads** | Real: destination chosen by Threadix, progress/speed sampled from the growing file, persistent history, open / reveal / delete. |
| **AI broadcast** | `lib/providers.ts` holds one selector set per site; each pane gets JS that types into its prompt box and presses send. |

### Project layout

```
src/                       React + TypeScript UI
  state/native.ts          native view layout manager  ← the performance-critical file
  state/store.ts           tabs, panes, bookmarks, history (Zustand)
  components/ pages/       chrome, omnibox, New Tab, Settings, Downloads, Workstation
  overlay/                 popout window contents
  lib/providers.ts         AI sites + prompt-injection adapters
  lib/mock.ts              browser-only fake backend (dev/tests)
src-tauri/
  src/views.rs             create/position/navigate native webviews
  src/content.rs           the 3 commands web pages may call + injected script loader
  src/overlay.rs           popout window
  src/portable.rs          portable mode (data beside the exe)
  src/downloads.rs         download manager
  src/store.rs             settings + durable storage
  scripts/init.js          script injected into every page
  capabilities/            least-privilege permissions
```

## What was verified (and what wasn't)

I ran the **real app** (not just the UI) under a virtual display on Linux/WebKitGTK and drove it with synthetic
mouse/keyboard input. Confirmed working end to end:

- frameless window; React chrome; real native webviews positioned over their slots; tab switching keeps page state
- page title / favicon / URL events; tracker blocking (a page's tracker call is blocked and counted)
- web pages can call **only** the 3 allow-listed commands (a page's attempt to call `settings_get` is rejected by Tauri)
- keyboard shortcuts forwarded from inside a page (Ctrl+T from a live page opens a tab)
- `window.open()`, `target=_blank` and Ctrl/middle-click open tabs
- a real 24 MB download: redirected to your folder, live progress/speed, completion, persisted history, notification
- popout window: placement, instant show, close-on-blur, actions that travel overlay → main window
- settings changed in the popout update the main window live and persist
- AI workstation: 3 panes, one prompt delivered into every pane's prompt box (against local stand-in pages)
- omnibox suggestions over native panes (scrim hides the native views), session persistence

Also 20 automated UI-behaviour checks (`tests/ui_behaviour.py`, Chromium, mock backend) and an IPC-batching check:
**0 native-layout calls when idle, ≤1 batched call per frame while dragging, only changed views sent.**

**Not verified here:** Windows and macOS (no machine available) — the code is portable and uses only cross-platform
Tauri APIs, but please smoke-test there. **Not verified:** the real Claude / ChatGPT / Gemini sites (no network access
in my sandbox) — prompt injection is tested against stand-in pages with the same generic fallback path; the
site-specific selectors in `src/lib/providers.ts` are best-effort and may need a tweak.

### Re-running the native end-to-end check
`tests/e2e-native/` holds the fixture site (title, favicon, popup, tracker call, slow 24 MB download) used above.
Serve it with `python3 tests/e2e-native/slow_server.py` (port 8743), point a tab or workstation pane at
`http://127.0.0.1:8743/index.html`, and exercise the links.

### Lessons baked into the code (found only by running the real app)
- **Linux/WebKit shares one download handler across every webview**, and the first-registered one wins, so *every*
  webview carries the real handler (`lib.rs`, `overlay.rs`).
- **Hidden windows never run `requestAnimationFrame`** — window/popout reveal handshakes use microtasks, not rAF.
- A navigation that becomes a download must not leave the tab "loading" — the UI restores the last settled URL.
- Capability URL patterns need explicit-port variants (`https://*:*`), or pages on non-default ports lose the bridge.
- Tracker-blocking patches are never installed in AI panes or on auth/challenge hosts (bot-detection safety).

## Honest limitations

- **Prompt broadcast is best-effort.** AI sites change their markup; if one stops accepting broadcast prompts,
  fix its selectors in `src/lib/providers.ts` (one line per site). Generic fallbacks are tried first.
- **Tracker blocking** hooks `fetch`/XHR/beacons and dynamically inserted `<script>/<img>/<iframe>` against a curated
  third-party list. Webviews don't expose network-level request interception, so parser-inserted static tags can't be
  stopped. The *Do Not Track* toggle sets `navigator.doNotTrack` / Global Privacy Control; webviews can't add request
  headers.
- **Downloads can't pause/cancel** — webview engines don't expose it, so the UI doesn't pretend.
- **The New Tab page is yours to arrange** (pencil, bottom right). `src/lib/home.ts` holds the shape, limits and repair of
  what was saved (`kv` key `home`); a picture is kept apart (`wallpaper`), shrunk to 2560 px. Widgets sit on 12 columns
  in list order, so moving one is moving it in the list. Nothing is saved if the page could not be read at start.
- **Home tiles** (Mail, Calendar, Docs, Repos) are quick links you configure. Showing unread counts or PRs needs
  per-service sign-in, which I deliberately didn't fake.
- **Google sign-in** inside embedded webviews is sometimes restricted by Google. Claude and ChatGPT email/SSO logins
  work normally.
- Windows and macOS are the primary targets. Linux works (WebKitGTK) but multiwebview there is the least mature;
  on Linux every popup becomes a tab (WebKitGTK reports no window size), and popout transparency needs a compositor.
- Not included yet: several windows, tab groups, sync. Updates: see RELEASING.md.

## Extensions

- `extensions/<name>` runs, `extensions-off/<name>` is kept but does not, `extensions-next/<name>` was
  downloaded and moves in at the next start. `extensions.json` says which are off and which are to go.
  Every change waits for a restart: the engine holds the files of what is running, and all views must
  agree on whether extensions are on (`extensions.rs`).
- They are loaded once per profile, before its first page. Loading one again restarts it and cuts it off
  from every open page, so a view never does that for itself.
- A background part gets `scripts/extension.js` too: at start its folder is given `threadix-worker.js`,
  which runs that and then the extension's own worker. It is told the page shown last is the current one.
- Packages come only from the Chrome Web Store, over HTTPS. The header must be about the extension that
  was asked for; the signature is not checked (`crx.rs`). The store's key is written into the manifest so
  the extension keeps its real id.
- A new extension arrives turned off, so what it may do can be read first. An update keeps its choice.
- WebView2 has no toolbar, so an extension's popup opens in a small window of our own
  (`extension_window.rs`). The window can call none of the app's commands and stays on that extension's pages.
- They do not update by themselves. "Get the latest version" on the Extensions page downloads again.

## The tab card

The popout window draws it. `overlay.rs` shows it with `SWP_NOACTIVATE`, because the window library always
activates what it shows, which would take the keyboard from the page. It never replaces an open menu.

## Saving, and when it goes wrong

- Bookmarks, history and closed tabs are one saved item (`app`). `src/state/saved.ts` reads it: if it cannot be read,
  saving stays off for that run, so an empty start never replaces it. Damaged text is copied to `app-damaged` first.
- `startPersistence` saves at most 0.6 s after a change and retries a failed save, waiting longer each time (up to 1 min).
- A mistake while drawing one of our pages shows "This page stopped working" there; the rest goes on (`ErrorBoundary`).

## Address bar

`@tabs`, `@bookmarks` and `@history` search only there and are never sent for suggestions. `@google`, `@bing`, `@brave`
and `@duckduckgo` use that engine once. Names of files (`notes.txt`, `node.js`) are searched; add a slash to open one as a site.
