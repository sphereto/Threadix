# Keyboard shortcuts

Threadix follows Chrome, so switching from Chrome feels the same. There is one table, `src/shortcuts.json`. The
app (`src/lib/keys.ts`), web pages (`src-tauri/scripts/init.js`, which gets the table from the backend) and the
backend's allow-list (`src-tauri/src/content.rs`) all read it, so a key means the same thing everywhere. The tests in
`src/lib/keys.test.ts`, `src-tauri/scripts/init.test.mjs` and `src-tauri/src/content_tests.rs` check that they agree.

## The rules (from Chrome)

1. **Reserved keys** never reach the web page: new tab, close tab, reopen tab, next and previous tab, private tab,
   and Ctrl+Shift+A, which opens the AI panes and has no meaning a page would expect.
   (Chrome reserves new tab, close tab, reopen tab, next and previous tab, and the new-window keys.)
2. **Everything else goes to the page first.** The page may handle the key (Google Docs uses Ctrl+S, Ctrl+P and Ctrl+F;
   GitHub and Slack use Ctrl+K). If it calls `preventDefault`, the browser does nothing. If it does not, the browser acts.
3. **A held key runs once**, except the commands in `repeat`: next and previous tab, move tab, find next and previous.
   This is Chrome's `IsCommandRepeatable`. So a held Ctrl+T opens one tab, and a held Ctrl+W closes one.
4. **Esc** stops loading but still reaches the page (`observe`).

While a page is loading its own script may not be answering, so on Windows the shell also takes keys straight from the
engine (`src-tauri/src/page_keys.rs`): reserved keys always, every other shortcut only until the page has loaded.

## Adding a shortcut

Add the key to `keys` in `src/shortcuts.json` and a command case in `runCommand` (`src/state/commands.ts`).
Add it to `rows` to show it in Settings → Shortcuts. Put it in `reserved` or `repeat` only if Chrome does.

## Not handled by Threadix (left to the engine, or not available)

Ctrl+N and Ctrl+Shift+W need several windows (planned as its own task). Ctrl+S, Ctrl+U, Ctrl+O and Ctrl+Shift+R /
Ctrl+F5 are not mapped, so the web engine's own handling applies, if it has any. F1, F7, F10, Shift+Esc,
Ctrl+Shift+M is not built. In the address bar Enter uses the current tab, and Ctrl+Enter or Alt+Enter opens a
new one (Chrome uses Ctrl+Enter to add www and .com). Ctrl+Shift+A opens the AI panes (in Chrome it is tab search).

## Sources

Google's list: https://support.google.com/chrome/answer/157179. Held-key and reserved-key rules were read from the
Chromium source (`chrome/browser/ui/views/frame/browser_view.cc`, `accelerator_table.cc`,
`chrome/browser/ui/browser_command_controller.cc`); the repeat list was read from an older revision.
