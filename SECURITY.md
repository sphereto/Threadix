# Security Policy

## Reporting a vulnerability

Please do **not** open a public issue for security problems.

Report privately through GitHub's "Report a vulnerability" button on the Security tab.

Include a description, steps to reproduce, and the affected version. You can expect an
acknowledgement within a few days.

## Supported versions

Security fixes are applied to the latest release.

## What Threadix does and does not protect

Threadix keeps your logins encrypted at rest (XChaCha20-Poly1305). The key is protected by a
6-digit PIN or a passphrase through Argon2id.

- A **6-digit PIN** has only a million possibilities. Someone who copies the whole drive can try
  them offline, and the app's lockout does not slow that down. Use a **passphrase of 12 or more
  characters** if that matters to you.
- Threadix locks itself after 30 minutes without keyboard or mouse use by default (Settings). Locking
  closes every session and wipes their working data from the computer.
- While unlocked, session data is on the computer's disk. Threadix deletes it on lock and exit,
  but a crash or power loss can leave it behind until the next launch.
- Pages you open run in Microsoft Edge WebView2. Threadix does not sandbox them beyond what
  WebView2 provides.
- Release builds are not code-signed yet, so Windows SmartScreen may warn on first run.
