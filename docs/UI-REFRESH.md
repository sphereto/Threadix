# UI refresh: what changed

Visual and interaction polish only. No backend, contract, or behaviour changes (`node scripts/check-contract.mjs` unchanged).

* Type: the Instrument Serif display face is gone. The time, the app name, page titles, the temperature and the stat numbers use **Geist Pixel (Square)**, the solid-pixel variant (`src/assets/fonts/`, SIL OFL 1.1, licence file included; token `--font-pixel`). `@fontsource/instrument-serif` was removed.
* Accent: the default is now **dark maroon** `#7f1d2d` (first swatch in `ACCENTS`; people who already picked a colour keep theirs). A dark accent is too dim for thin lines on black, so `state/settings.ts` also sets a lighter sibling of the same hue (`--ac-hi` for rings, underlines, progress, `--ac-text` for small text). Solid fills (buttons, toggles, tab icon, today's bar) use the true maroon.
* Labels: small eyebrows and tags are mono uppercase again, as in the reference. Section headings in Settings and menus are normal headings.
* New Tab greeting is two-tone and light ("Good morning," then the name dimmed), as in the reference.
* New Tab: content is centred as one composed block (`.nt-in`), larger time, readable stats (value over label), roomier cards.
* Settings: column is centred, real section headings, accent marker on the current section, softer fields and segmented control. Repeated "Address opened by the New Tab tile" hints removed.
* Tabs: clearer inactive text, close button on hover/active only, scrollable strip with edge fades (tabs no longer spill over **+** and the window buttons beyond ~27 tabs), animated open/close/reorder (up to 24 tabs, plain above), sliding active pill.
* Omnibox: tinted monogram icons (nothing fetched), what you typed is highlighted, sentence-case tags, roomier rows.
* Toast: shown over the address bar. It used to sit below the toolbar, where native page views paint over it.
* Popups: darker ring so they lift off black; slightly larger radii. Surface tokens in `tokens.css` gained a little separation.
* New dependency: `motion` (MIT). Motion helpers live in `src/lib/motion.tsx`; timing tokens (`--dur-*`, `--ease-*`) are in `tokens.css`.
* Tests: `tests/*.py` count `.tab:not([aria-hidden])` because a closing tab stays in the DOM ~120 ms while it animates out.

Not yet checked on a real Windows build: strip scrolling, toast visibility over a page, popout shadow.
