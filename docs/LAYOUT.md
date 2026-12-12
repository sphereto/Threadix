# Layout

```
 tabs   [ board.example.com ] [ notes.example.com ] [ + ]                       _ [] x
 bar    [v] [ Claude ] [ ChatGPT ]  ( Search or enter address        <  >  ⟳ )  ⤓ 🔒 ⋮
 body   either the active tab's page,
        or the open sessions side by side:  [ Claude  |  ChatGPT ]   + prompt for all
```

- **Tabs** are shared (one login for all). **Sessions** are isolated (their own logins).
- **The `v` menu** lists profiles (groups of sessions) and holds "Add session". One profile is on the bar at a time;
  switching starts with all of its sessions closed.
- **A session chip** opens or closes its pane. Open sessions are shown side by side with draggable dividers, **instead of** the
  tab page, never together with it. Clicking a tab closes the sessions and shows the tab; no tab is marked current while
  sessions are shown.
- **Ctrl+Tab / Ctrl+Shift+Tab** walk the tabs in strip order, like Chrome. From the sessions, the first press returns to the
  tab you were on before; the next one moves on.
- The address bar always opens a tab. While sessions are shown it is empty and its arrows and reload are off.
- Hidden pages (other tabs, closed sessions) stay loaded, then are suspended and later unloaded (T7).
