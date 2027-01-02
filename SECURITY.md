# Security Policy

## Reporting a vulnerability

Please do **not** open a public issue for security problems.

Report privately through GitHub's "Report a vulnerability" button on the Security tab.

Include a description, steps to reproduce, and the affected version. You can expect an
acknowledgement within a few days.

## Supported versions

Security fixes are applied to the latest release.

## What Threadix protects

- **Saved data is encrypted** (XChaCha20-Poly1305): history, bookmarks, tabs, settings, downloads list. With a
  password (Argon2id) it cannot be read without it. Without one, the key is a file beside the data, which
  protects nothing if both are copied.
- **Locking** hides, mutes and covers every page, refuses every command, and closes sign-in windows, private tabs,
  and pages that have developer tools open or were given the camera or microphone.
- **Deleting the lock file** does not open the browser: the sign-ins it guarded are deleted at the next start.
- **Web pages** can send three narrow messages to the browser. Each needs a secret of that page view and is
  limited in number; a shortcut counts only if Windows saw the key pressed. Nothing a page says is trusted.
- **AI panes** each have an engine profile of their own. What a pane opens on its own site stays in it.
- **Diagnostics** are plain files on this computer. No web address is written to them, and nothing is sent.

## What it does not

- **The engine's own folder is not encrypted by Threadix**: sign-ins, site storage and cache are in
  `%LOCALAPPDATA%\Threadix\work` and protected by your Windows account only. Someone using that account, or a
  program running in it, can reach them, also while Threadix is locked. Turn on BitLocker, and turn on "forget
  sign-ins on exit" on a shared computer. Uninstalling with "Delete the application data" removes the folder.
- After you clear history, the encrypted backup holds the earlier copy until the next save replaces it.
- Pages run in Microsoft Edge WebView2; Threadix adds no sandbox of its own.
- The installer is not signed with a Microsoft-trusted certificate, so SmartScreen may warn. Updates are signed
  with a key of our own and refused without it.
