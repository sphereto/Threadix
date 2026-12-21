# Design system

Tokens live in `src/styles/tokens.css`. Use them instead of raw values.

| Kind | Tokens |
|---|---|
| Spacing | `--sp-1` to `--sp-8`: 2, 4, 8, 12, 16, 24, 32, 48 |
| Type | `--fs-xs` to `--fs-2xl`: 12, 13, 14, 16, 24, 32; weights 400, 500, 600 |
| Radius | `--r-1` chips, `--r-2` controls, `--r-3` cards and popovers, `--r-4` modals |
| Control height | `--h-sm` 24, `--h-md` 32 (default), `--h-lg` 40 |
| Focus | `--focus-w`, `--focus-color` |

Shared controls are in `src/styles/controls.css` (`.btn`, `.field`, `.sg`, `.tg`, `.card`, `.rw`, `.lk`) and `base.css` (`.ib`).
Focus rules belong in `src/styles/focus.css` only (the lock screen's field is the one exception, as its stylesheet loads separately). Do not add `box-shadow` halos.

Screen styles use the same scale. Deliberate exceptions: display sizes above 40px (the clock), multiples of 4 used for icon insets and layout widths, pill shapes, toggles and the pane divider.
