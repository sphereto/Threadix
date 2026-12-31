import { useMemo, useState } from "react";
import { Favicon } from "../components/Favicon";
import { dayGroup } from "../lib/format";
import { RANGES, searchHistory, type Range } from "../lib/history";
import { Icon } from "../components/Icon";
import { Toggle } from "../components/Controls";
import { displayUrl, hostOf, internalUrlFor } from "../lib/url";
import { patchSettings, useSettings } from "../state/settings";
import { useApp } from "../state/store";
import type { HistoryEntry } from "../types";

const STEP = 300;

/** The tabs closed last, newest first. Each opens again where it was. */
function RecentlyClosed() {
  const closed = useApp((s) => s.closed);
  const [all, setAll] = useState(false);
  if (!closed.length) return null;
  return (
    <section aria-label="Recently closed">
      <div className="sec2" style={{ marginTop: 20 }}>Recently closed</div>
      <div className="card">
        {closed.slice(0, all ? undefined : 5).map((c, i) => (
          <div className="hrow" key={i}>
            <button className="hgo" title={c.url || internalUrlFor(c.kind)} onClick={() => void useApp.getState().reopenClosed(c)}>
              <Favicon letter={c.title || hostOf(c.url)} />
              <span className="ht">{c.title || hostOf(c.url)}</span>
              <span className="hu">{c.url ? hostOf(c.url) : internalUrlFor(c.kind)}</span>
            </button>
          </div>
        ))}
      </div>
      {closed.length > 5 && <button className="lk" onClick={() => setAll(!all)}>{all ? "Show fewer" : `Show all ${closed.length}`}</button>}
    </section>
  );
}

export function HistoryPage() {
  const all = useApp((s) => s.history);
  const closedN = useApp((s) => s.closed.length);
  const record = useSettings((s) => s.recordHistory);
  const [q, setQ] = useState("");
  const [armed, setArmed] = useState(false);
  const [range, setRange] = useState<Range>("hour");
  const [limit, setLimit] = useState(STEP);
  const [picked, setPicked] = useState<ReadonlySet<string>>(new Set());
  const needle = q.trim();
  // imported pages are kept by use, not by date, so the order is made here
  const found = useMemo(() => searchHistory(all, needle), [all, needle]);
  const shown = found.slice(0, limit);
  const chosen = found.filter((h) => picked.has(h.url)); // never one the search has hidden
  const days = new Map<string, HistoryEntry[]>();
  for (const h of shown) {
    const day = dayGroup(h.ts);
    days.set(day, [...(days.get(day) ?? []), h]);
  }
  const pick = (url: string, on: boolean) =>
    setPicked((p) => {
      const next = new Set(p);
      if (on) next.add(url);
      else next.delete(url);
      return next;
    });
  const forget = (entries: HistoryEntry[]) => {
    const urls = new Set(entries.map((h) => h.url));
    useApp.getState().forgetPages((h) => urls.has(h.url));
    setPicked(new Set());
  };

  return (
    <main className="pg dlpg">
      <div className="ct">
        <div className="head">
          <h1 className="h1">History</h1>
          <div className="hist-tools">
            <label className="hist-save">
              Save history <Toggle on={record} onChange={(v) => patchSettings({ recordHistory: v })} label="Save history" />
            </label>
            <select className="field hist-range" aria-label="What to clear" value={range} onChange={(e) => (setRange(e.target.value as Range), setArmed(false))}>
              {RANGES.map((r) => <option key={r.range} value={r.range}>{r.label}</option>)}
            </select>
            <button
              className="btn"
              disabled={!all.length && !closedN}
              onBlur={() => setArmed(false)}
              onClick={() => {
                // clearing everything asks once more; the shorter ones only have Undo
                if (range === "all" && !armed) return setArmed(true);
                useApp.getState().clearHistory(range);
                setArmed(false);
              }}
            >
              {armed ? "Press again to clear" : "Clear"}
            </button>
          </div>
        </div>
        <label className="srch">
          <Icon name="search" />
          <input value={q} onChange={(e) => (setQ(e.target.value), setLimit(STEP))} placeholder="Search history, or site:example.com" aria-label="Search history" spellCheck={false} />
        </label>
        {chosen.length > 0 && (
          <div className="hist-pick" role="group" aria-label="Selected pages">
            <b>{chosen.length} selected</b>
            <button className="btn" onClick={() => (chosen.slice(0, 20).forEach((h) => void useApp.getState().newTab({ url: h.url, title: h.title, background: true })), setPicked(new Set()))}>
              {chosen.length > 20 ? "Open the first 20" : "Open in tabs"}
            </button>
            <button className="btn" onClick={() => forget(chosen)}>Remove</button>
            <button className="lk" onClick={() => setPicked(new Set())}>Cancel</button>
          </div>
        )}
        {!needle && <RecentlyClosed />}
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
                    <input type="checkbox" className="hpick" checked={picked.has(h.url)} aria-label={`Select ${h.title || h.url}`} onChange={(e) => pick(h.url, e.target.checked)} />
                    <button className="hgo" title={displayUrl(h.url)} onClick={() => useApp.getState().openUrl(h.url, { newTab: true })}>
                      <Favicon letter={h.title || hostOf(h.url)} />
                      <span className="ht">{h.title || hostOf(h.url)}</span>
                      <span className="hu">{hostOf(h.url)}</span>
                    </button>
                    <time>{new Date(h.ts).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}</time>
                    <button className="ib" title="More from this site" aria-label={`More from ${hostOf(h.url)}`} onClick={() => (setQ(`site:${hostOf(h.url)}`), setLimit(STEP))}>
                      <Icon name="search" />
                    </button>
                    <button className="ib" aria-label={`Remove ${h.title || h.url}`} onClick={() => forget([h])}>
                      <Icon name="close" />
                    </button>
                  </div>
                ))}
              </div>
            </section>
          ))
        )}
        {found.length > limit && (
          <p className="hist-more"><button className="btn" onClick={() => setLimit(limit + STEP)}>Show older ({(found.length - limit).toLocaleString()} more)</button></p>
        )}
      </div>
    </main>
  );
}
