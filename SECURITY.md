# Security Policy

## Reporting a vulnerability

Please do **not** open a public issue for security problems.

Report privately through GitHub's "Report a vulnerability" button on the Security tab.

Include a description, steps to reproduce, and the affected version. You can expect an
acknowledgement within a few days.

## Supported versions

Security fixes are applied to the latest release.

## What Threadix does and does not protect (milestone M1)

This build is the browser merged into the security-core project, **before** the lock is wired in:

- **There is no lock screen and no encryption yet.** Cookies, logins, local storage, history, bookmarks and
  the downloads list are stored as ordinary files. In portable mode they sit unencrypted in `ThreadixData/`
  beside the exe. Do not use this build for anything sensitive on a drive you could lose.
- Web pages can call three narrow backend commands (`content_report`, `content_shortcut`, `content_scroll`).
  They are validated and rate-limited, but any page can call them. A per-page secret is planned.
- Pages run in Microsoft Edge WebView2. Threadix does not sandbox them beyond what WebView2 provides.
- Release builds are not code-signed yet, so Windows SmartScreen may warn on first run.

The security core in `crates/` (PIN or passphrase with Argon2id, XChaCha20-Poly1305 encrypted storage,
lockout, auto-lock) is written and tested but not wired into this build yet. See `docs/MERGE.md`
for when each part arrives.
