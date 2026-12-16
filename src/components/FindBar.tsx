import { useState } from "react";
import { call } from "../lib/tauri";
import { tabLabel } from "../state/native";
import { useFind } from "../state/find";
import { useApp } from "../state/store";

/** Find for when the app has the keyboard. With the page focused, Ctrl+F opens the engine's own bar. */
export function FindBar() {
  const id = useFind((s) => s.tabId);
  const active = useApp((s) => s.activeId);
  const [q, setQ] = useState("");
  if (!id || id !== active) return null;
  const find = (back: boolean) =>
    q && void call("view_eval", { label: tabLabel(id), js: `window.find(${JSON.stringify(q)}, false, ${back}, true)` });
  return (
    <div className="bmbar" role="search">
      <input
        autoFocus
        aria-label="Find in page"
        placeholder="Find in page"
        value={q}
        onChange={(e) => setQ(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") find(e.shiftKey);
          else if (e.key === "Escape") useFind.setState({ tabId: null });
        }}
      />
      <button onClick={() => find(true)}>Previous</button>
      <button onClick={() => find(false)}>Next</button>
      <button aria-label="Close find" onClick={() => useFind.setState({ tabId: null })}>×</button>
    </div>
  );
}
