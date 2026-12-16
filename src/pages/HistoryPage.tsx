import { useState } from "react";
import { patchSettings, useSettings } from "../state/settings";
import { useApp } from "../state/store";

export function HistoryPage() {
  const all = useApp((s) => s.history);
  const record = useSettings((s) => s.recordHistory);
  const [q, setQ] = useState("");
  const [armed, setArmed] = useState(false);
  const needle = q.trim().toLowerCase();
  const found = needle ? all.filter((h) => `${h.title} ${h.url}`.toLowerCase().includes(needle)) : all;
  return (
    <div className="hist">
      <h1>History</h1>
      <div className="hist-tools">
        <input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Search history" aria-label="Search history" />
        <label>
          <input type="checkbox" checked={record} onChange={(e) => patchSettings({ recordHistory: e.target.checked })} /> Save history
        </label>
        <button
          className="btn"
          disabled={!all.length}
          onBlur={() => setArmed(false)}
          onClick={() => {
            if (armed) useApp.setState({ history: [] });
            setArmed(!armed);
          }}
        >
          {armed ? "Press again to clear" : "Clear all"}
        </button>
      </div>
      {!found.length && <p>Nothing here.</p>}
      {found.slice(0, 300).map((h) => (
        <div className="hist-row" key={h.url}>
          <time>{new Date(h.ts).toLocaleString()}</time>
          <button title={h.url} onClick={() => useApp.getState().openUrl(h.url, { newTab: true })}>{h.title || h.url}</button>
          <button aria-label={`Remove ${h.title || h.url}`} onClick={() => useApp.setState((s) => ({ history: s.history.filter((x) => x.url !== h.url) }))}>×</button>
        </div>
      ))}
      {found.length > 300 && <p>Showing the newest 300. Search to find older pages.</p>}
    </div>
  );
}
