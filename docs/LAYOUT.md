# Layout

## Model A (chosen): tab page + panes, one resizable row

The window is a tab strip on top, a toolbar under it, and the content area below.

- **Tab strip:** shared sessions. These are ordinary browser tabs sharing one profile (logins, cache,
  history). Searching in the address bar opens a new tab here.
- **Toolbar chips:** isolated sessions (AI and web sites, each with its own logins and storage).
  A chip is a toggle. Click to open it as a pane, click again to close it. Several can be open.
- **Content area:** one row made of **the active tab's page first, then the open panes in the order they
  were opened**. Dividers between them drag; no fixed 1, 2, 3 or 4 layouts.

```
 tabs:     [ New tab ][ docs.rs ][ + ]
 toolbar:  < > r  [ address / search ]   ( Claude )  ( ChatGPT )  ( Gemini ) ...
 content:  +-------------------+-----------+-----------+
           |  active tab page  |  Claude   |  ChatGPT  |   <- drag the dividers
           +-------------------+-----------+-----------+
```

Who does what:
- The **interface** computes rectangles from the weights and sends them with `set_frames`.
  There is no layout math in Rust.
- The **backend** stores which panes are open and their weights (encrypted), and enforces the rules
  (at most 6 panes, weights kept positive, a closed or removed session leaves no stale pane).
- An internal tab (`threadix://newtab`, settings, downloads, history) is drawn by the interface and has no
  webview; with such a tab active the row is just the panes.

Weights are ratios keyed by `tab` or a session id. A missing key counts as 1.

## Parked: Model B (takeover)

While any isolated pane is on, the content area shows **only** those panes (as Streamline did), and the
active tab is hidden until every pane is toggled off. Nothing in the backend prevents this: it is purely
which frames the interface sends. If it is wanted later it can be a setting ("Panes replace the tab page").
