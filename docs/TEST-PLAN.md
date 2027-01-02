# Test plan: M1 (parity)

M1 is the browser build running inside the Threadix repo. It should behave **exactly like the build you already
tested**. Anything that differs is a bug in the merge.

Use a portable build from **Actions > CI** (artifact `threadix-portable-N`): unzip, run `Threadix.exe`.

- [ ] Starts without a white flash, window is draggable, minimise / maximise / close work.
- [ ] A `ThreadixData` folder appears beside the exe (portable mode), and no data goes to your Windows profile.
- [ ] New tab page: greeting, weather (if you set a place), shortcuts, recent sites.
- [ ] New tab page: open Recent activity and Notifications, scroll, swipe a notification left. Smooth, and never past the bottom.
- [ ] New tab page: pencil, drag and size a widget, choose your own picture, Done, restart. All kept.
- [ ] Type a site in the address bar: it opens in a new view. Type words: it searches. Suggestions appear and
      do not get hidden behind the page.
- [ ] Back, forward, reload, stop. Favicons and titles appear on tabs. Tabs reorder and close.
- [ ] Sign in to a site that uses a popup (for example Google). The popup works and the login completes.
- [ ] Downloads: a file downloads with a progress bar, "show in folder" and "open" work.
- [ ] The popout menu / downloads / settings open under their buttons and close when you click away.
- [ ] AI workstation: add two assistants, drag the divider, send one prompt to both.
- [ ] Bookmarks, history, and settings survive a restart.
- [ ] F12 opens developer tools. Ctrl+T / Ctrl+W / Ctrl+L / Ctrl+Tab work, including when a page has focus.

Report differences from the build you tested, with **Settings > diagnostics** if it has them.

## What CI checks without you

`tests/e2e_windows.py` runs the built exe on a Windows runner against a local website: first start, the address
bar, new-tab links (including a strict site), Ctrl+click, downloads with pause/resume/cancel, the tab hover card, Chrome history import, bookmark export, find in page, the unsaved-work prompt, links a page opens through a blank window (as Gmail does), real key presses over a
loading or busy page, Ctrl+Shift+A, sync scrolling between AI panes, an unpacked extension with its popup, adding one from the Chrome Web Store, turning them on and off, a second launch
handing over a link, tab speed, SmartScreen, the page snapshot, a password, and staying signed in after a quit.
Failures show as annotations on the run. Still only checkable by hand: Google and other real sign-ins, Gmail
itself, drag and drop into a page, password saving, video full screen, the installer and default browser, and
how it all feels.

`tests/depth_behaviour.py` checks, in Chromium with a stand-in for Rust: address bar edge cases, private tabs leaving
nothing behind, reopening tabs in place, Undo, history, downloads, editing bookmarks, and saves that fail or are damaged.

## By hand: everyday features

1. Close a tab in the middle, press Ctrl+Shift+T: it returns to the same place.
2. In a private tab, Ctrl+click a link: the new tab is private too. History shows nothing from either.
3. Move a downloaded file in Explorer, come back to Downloads: it says "File moved or deleted".
4. Open a downloaded PDF in a program that locks it, choose Delete file: you are told it could not be deleted.

## By hand: updates (needs two releases, see RELEASING.md)

1. Install the older release. Within a minute of starting, ⋮ gets a dot and its menu says the new version is ready.
2. Sign in to a site, press Restart: a small progress bar, then Threadix is back with your tabs, still signed in.
3. Settings > About shows the new version and says it is the newest.
4. With a download running, Restart warns first.

## By hand: menus and the personal menu

1. Right-click a tab, a bookmark and a page: no empty space at the bottom, icons on the left, keys on the right.
2. Press just beside an open menu, on the page: it closes.
3. Open ⋮ on a page and press + three times: the page grows each time and the menu stays open.
4. Make the window short and open ⋮: the middle scrolls, and Settings, Overview and Exit stay in view.
5. Exit in that menu closes Threadix. The next start brings your tabs back.

## By hand: extensions and popouts

1. Open uBlock Origin Lite in the Chrome Web Store, choose "Add to Threadix", turn it on, restart. Ads are gone.
2. Do the same with Bitwarden. Sign in from its popup, then try filling a login on a page.
   Have three sites open: the popup must offer the login for the one on screen. On a private tab it must offer none.
   Its pop-out button and its settings open a window of their own.
3. Rest the pointer on a tab while a video plays: the video does not blink, and typing still reaches the page.
4. Open the profiles menu over a page: the page stays visible.
5. Lock while an extension's popup is open: it closes.

## After the security fixes (0.2.1)

Checked by CI on Windows: a sign-in window that answers its page, closes itself and is closed by the lock; a page that
closes itself; uninstalling with and without the data. `tests/safety_behaviour.py` covers the interface's part. By hand:

1. Sign in somewhere with "Continue with Google": the window says `accounts.google.com - ...`, and closes when done.
2. Play a video, lock: silence. Unlock: the sound is back, a tab you had muted stays muted.
3. Join a call with the microphone, lock: the page is closed. Unlock: it loads again.
4. Type in a form, close the window: you are asked. Press close twice, five seconds apart: it closes.
5. In a page, try Ctrl+F, Ctrl+P, Ctrl+plus, Ctrl+minus, F12 and Alt+Left: all still work. On a keyboard that is not US too.
6. Download two files from one page: the engine asks once whether the site may.
7. Open Google, then a page with a captcha: the tab keeps the page's own name.
8. Type half a search, click the page, switch tabs and back: the text is still there. Escape gives the address back.
9. While a slow page loads, enter another address: it stays in the bar until that page appears.
