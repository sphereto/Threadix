# Releases and updates

An installed Threadix looks at the newest published release every few hours, downloads its installer, checks that it
carries your signature, and installs it at the next start. A portable copy only says that there is a newer version.

## Once: make the signing key

The key proves that an update comes from you. **If it is lost, copies already installed can never be updated again**, only
reinstalled by hand. Anyone who has it and its password can make updates your copies accept.

It needs a terminal. Without a computer, use one in the browser: on the repository's page, **Code > Codespaces > Create
codespace on main** (GitHub includes free hours).

1. Run this. Answer `y` if it asks to install something, then choose a password. Nothing shows while you type it, and
   it asks twice:

   ```bash
   npx @tauri-apps/cli@2 signer generate -w ~/threadix.key
   ```

2. Show the private key, and then the public one:

   ```bash
   cat ~/threadix.key; echo
   ```

   ```bash
   cat ~/threadix.key.pub; echo
   ```

3. Each is one long line; copy all of it and nothing else. Save both, and the password, in your password manager. Never put the private one in the repository, an issue or a chat.
4. In the repository, open **Settings > Secrets and variables > Actions**:
   - tab **Secrets**, New repository secret: `UPDATE_PRIVATE_KEY`, the private key
   - tab **Secrets**, New repository secret: `UPDATE_KEY_PASSWORD`, the password
   - tab **Variables**, New repository variable: `UPDATE_PUBLIC_KEY`, the public key
5. Delete the codespace.

## Each release

1. Give it a new, higher version: `node scripts/set-version.mjs 0.3.0`, then `cargo update --workspace`, and push.
2. **Actions > Release > Run workflow**, and enter the version.
3. It tests, builds and signs, and lets the previous release update itself to this one on a real Windows machine.
4. It leaves a draft under **Releases**. Publish it: from then on installed copies find it. Nothing reaches them before.

A pre-release is not offered to anyone. To stop a bad release, delete it or mark it as a pre-release; copies that already
have it need a release with a higher version.

## Things to know

- Only a copy installed from a build **made after the key was set up** updates itself. Settings > About says so.
- CI's own installers have the version in the code, so they update to the next higher release.
- The installer closes every running Threadix of the same Windows account, a portable one included.
