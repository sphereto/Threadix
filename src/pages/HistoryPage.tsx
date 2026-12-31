import { useMemo, useState } from "react";
import { Favicon } from "../components/Favicon";
import { dateGroup } from "../lib/format";
import { Icon } from "../components/Icon";
import { Toggle } from "../components/Controls";
import { hostOf } from "../lib/url";
import { patchSettings, useSettings } from "../state/settings";
import { useApp } from "../state/store";

export function HistoryPage() {
  const all = useApp((s) => s.history);
  const record = useSettings((s) => s.recordHistory);
  const [q, setQ] = useState("");
  const [armed, setArmed] = useState(false);
  const needle = q.trim().toLowerCase();
  // imported pages are kept by use, not by date, so the order is made here
  const found = useMemo(() => (needle ? all.filter((h) => `${h.title} ${h.url}`.toLowerCase().includes(needle)) : [...all]).sort((a, b) => b.ts - a.ts), [all, needle]);
  const shown = found.slice(0, 300);
  const days = new Map<string, typeof shown>();
  for (const h of shown) {
    const day = dateGroup(h.ts);
    days.set(day, [...(days.get(day) ?? []), h]);
  }
  return (
    <main className="pg dlpg">
      <div className="ct">
        <div className="head">
          <h1 className="h1">History</h1>
          <div className="hist-tools">
            <label className="hist-save">
              Save history <Toggle on={record} onChange={(v) => patchSettings({ recordHistory: v })} label="Save history" />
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
        </div>
        <label className="srch">
          <Icon name="search" />
          <input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Search history" aria-label="Search history" spellCheck={false} />
        </label>
        {!shown.length ? (
          <div className="card" style={{ marginTop: 20 }}>
            <div className="empty">
              <div className="glyph"><Icon name="history" /></div>
              <b>{needle ? "No matches" : "No history yet"}</b>
              {needle ? "Try another word." : record ? "Pages you visit will show up here." : "History is off, so nothing is being saved."}
            </div>
          </div>
        ) : (
          [...days].map(([day, rows], i) => (
            <section key={day} aria-label={day}>
              <div className="sec2" style={i === 0 ? { marginTop: 20 } : undefined}>{day}</div>
              <div className="card">
                {rows.map((h) => (
                  <div className="hrow" key={h.url}>
                    <button className="hgo" title={h.url} onClick={() => useApp.getState().openUrl(h.url, { newTab: true })}>
                      <Favicon letter={h.title || hostOf(h.url)} />
                      <span className="ht">{h.title || hostOf(h.url)}</span>
                      <span className="hu">{hostOf(h.url)}</span>
                    </button>
                    <time>{new Date(h.ts).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}</time>
                    <button className="ib" aria-label={`Remove ${h.title || h.url}`} onClick={() => useApp.setState((s) => ({ history: s.history.filter((x) => x.url !== h.url) }))}>
                      <Icon name="close" />
                    </button>
                  </div>
                ))}
              </div>
            </section>
          ))
        )}
        {found.length > 300 && <p className="hist-more">Showing the newest 300. Search to find older pages.</p>}
      </div>
    </main>
  );
}
