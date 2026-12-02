# First-run test plan (Windows 10 / 11)

Use a build from **Actions > Build** (installer or portable zip). Tick each line, and for anything that
fails note what you did, what you expected and what happened. Then press **Settings > Copy diagnostics**
and paste it into the report.

## 1. Start and security
- [ ] Portable zip: unzip, run `Threadix.exe`. A `ThreadixData` folder appears beside it.
- [ ] Installer: installs without admin, starts from the Start menu. Data is in `%APPDATA%\Threadix`.
- [ ] First run asks for a PIN or passphrase. A 5-digit PIN is refused; 6 digits and 12+ characters work.
- [ ] Restart: the lock screen appears. A wrong PIN counts down; the 6th wrong try shows a delay.
- [ ] Running a second copy on the same folder shows "already open".

## 2. Sessions and logins
- [ ] **+**, add `https://claude.ai`, sign in. Add a second site and sign in.
- [ ] Rename a tab (double-click). Drag tabs to reorder. Close one (click x twice).
- [ ] Layouts 1 / 2 / 3 show sessions side by side and resize with the window.
- [ ] **Lock**, then unlock: you are still signed in to both sites.
- [ ] Quit, start again, unlock: still signed in.
- [ ] A "Continue with Google" sign-in opens a small window and finishes.

## 2b. Shared and isolated tabs
- [ ] **+** shows **Shared** and **Isolated**. Add two **Shared** tabs on the same site: signing in on one signs in the other (reload it).
- [ ] Add an **Isolated** tab on that site: it is *not* signed in, and a different account can be used there.
- [ ] Lock and unlock: shared logins and the isolated login both survive.
- [ ] Close one shared tab: the other stays signed in. Close the last shared tab, add a new shared tab: signed out.
- [ ] Memory: with 3 shared tabs open there should be fewer `msedgewebview2.exe` processes than with 3 isolated tabs.
- [ ] **History** (Ctrl+H): pages from shared tabs appear with titles; isolated tabs add nothing. Search works; clicking opens it in the active tab; delete one and Clear all work.
- [ ] Settings > turn off "Remember pages": new visits are not recorded.

## 2c. Address bar and page info
- [ ] Type `claude.ai` (opens https), `localhost:3000` (http), and plain words (a search with your chosen engine).
- [ ] `javascript:alert(1)` is refused with a message, not run.
- [ ] Back and forward buttons are greyed out until there is somewhere to go back or forward to.
- [ ] Settings > Search: switching the engine changes where plain words search.

## 3. Everyday use
- [ ] Download a file: it lands in Downloads, a status appears in the toolbar, clicking it opens the folder.
- [ ] Drag a file into a chat page: it attaches.
- [ ] Back, forward, reload, and typing a new address all work.
- [ ] Shortcuts while a **chat page** has focus: Ctrl+T, Ctrl+L, Ctrl+Tab, Ctrl+1..9, Ctrl+Shift+L.
- [ ] Unplug networking for a minute, open a session: after about 45 s an error panel appears; it
      recovers when the network returns.

## 4. Memory and safety
- [ ] Open 3 sessions, show 1. After "pause hidden sessions" minutes, hidden ones show reduced memory
      in Task Manager (Details > msedgewebview2.exe). Opening one is instant and intact.
- [ ] Set auto-lock to 5 minutes, leave the PC alone: it locks.
- [ ] Lock, then check `%LOCALAPPDATA%\io.github.sphereto.threadix` has no `webview-*` data left.
- [ ] Pull the flash drive (portable): a warning banner appears; plug it back and it clears.
