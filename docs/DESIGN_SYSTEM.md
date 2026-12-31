# Design system

Tokens live in `src/styles/tokens.css`. Use them instead of raw values.

| Kind | Tokens |
|---|---|
| Spacing | `--sp-1` to `--sp-8`: 2, 4, 8, 12, 16, 24, 32, 48 |
| Type | `--fs-xs` to `--fs-2xl`: 12, 13, 14, 16, 24, 32; weights 400, 500, 600 |
| Radius | `--r-1` small marks, `--r-2` controls, `--r-3` cards and popovers, `--r-4` modals |
| Control height | `--h-sm` 24, `--h-md` 32 (default), `--h-lg` 40 |
| Top chrome | 8px above tabs, between tabs and address bar, and below it (6px compact) |
| Focus | `--focus-w`, `--focus-color` |

Shared controls are in `src/styles/controls.css` (`.btn`, `.field`, `.sg`, `.tg`, `.card`, `.rw`, `.lk`) and `base.css` (`.ib`).
Focus rules belong in `src/styles/focus.css` only (the lock screen's field is the one exception, as its stylesheet loads separately). Do not add `box-shadow` halos.

Screen styles use the same scale. Deliberate exceptions: display sizes above 40px (the clock), multiples of 4 used for icon insets and layout widths, pill shapes, toggles and the pane divider.

## Pages, lists and menus
- **Grid.** Every page of ours sits on 12 columns, 960px at most (`.pg`). Settings is 3 + 9; cards on Overview span 4.
- **Top of a page.** `PageHead` (name left, actions right), then the search box, then one connected filter.
- **Lists.** `ListRow` in `components/List.tsx` for every list: 56px (48px compact), a 32px mark, two lines, time, buttons.
- **Connected buttons.** `Segmented` for one choice out of two to six; arrow keys choose. `.bgroup` joins related actions. No pills
  on pages; the address bar and the New Tab search keep theirs.
- **Menus.** `Menu` and `MenuItem` in `components/Menu.tsx`: an icon on the left, the shortcut on the right (read from
  `shortcuts.json`, never typed in), lines between groups, the destructive one last and red. A panel is as tall as its content.

`tests/pages_behaviour.py` compares the real sizes on each page, so a page that drifts fails the test.

## Full-screen flows
Use `features/flow/Flow.tsx` for focused, multi-step tasks: centred content, one button, a small Back or Cancel link at the bottom, no progress bar. Menus, confirmations and short forms stay small. Choosing an option never advances a step; only the button does (give every other button `type="button"`).

## Undo
Reversible actions (closing a tab, removing a bookmark) show a toast with Undo. Actions that destroy data confirm first instead.

## Checks
| Check | Run |
|---|---|
| Tokens only, contrast | `npm run test:ui` |
| Keyboard, focus, flows | `npm run build && python tests/run_ui.py` |
| Screenshots | `python tests/visual.py` (`--update` to accept changes) |
