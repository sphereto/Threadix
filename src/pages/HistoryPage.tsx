import { useMemo, useState } from "react";
import { Favicon } from "../components/Favicon";
import { dayGroup } from "../lib/format";
import { RANGES, searchHistory, since, type Range } from "../lib/history";
import { Icon } from "../components/Icon";
import { Segmented, Toggle } from "../components/Controls";
import { ListRow, PageHead } from "../components/List";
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
      <div className="sec2">Recently closed</div>
      <div className="card">
        {closed.slice(0, all ? undefined : 5).map((c, i) => (
          <ListRow
            key={i}
            className="hrow"
            mark={<Favicon letter={c.title || hostOf(c.url)} />}
            title={c.title || hostOf(c.url)}
            meta={c.url ? hostOf(c.url) : internalUrlFor(c.kind)}
            tip={c.url || internalUrlFor(c.kind)}
            onOpen={() => void useApp.getState().reopenClosed(c)}
          />
        ))}
      </div>
      {closed.length > 5 && <button className="lk more" onClick={() => setAll(!all)}>{all ? "Show fewer" : `Show all ${closed.length}`}</button>}
    </section>
  );
}

export function HistoryPage() {
  const all = useApp((s) => s.history);
  const closedN = useApp((s) => s.closed.length);
  const record = useSettings((s) => s.recordHistory);
  const [q, setQ] = useState("");
  const [armed, setArmed] = useState(false);
  const [range, setRange] = useState<Range>("all");
  const [limit, setLimit] = useState(STEP);
  const [picked, setPicked] = useState<ReadonlySet<string>>(new Set());
  const needle = q.trim();
  // imported pages are kept by use, not by date, so the order is made here
  const inRange = useMemo(() => {
    const from = since(range);
    return all.filter((h) => h.ts >= from);
  }, [all, range]);
  const found = useMemo(() => searchHistory(inRange, needle), [inRange, needle]);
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
      <div className={`ct${chosen.length ? " picking" : ""}`}>
        <PageHead title="History">
          <label className="hist-save">
            Save history <Toggle on={record} onChange={(v) => patchSettings({ recordHistory: v })} label="Save history" />
          </label>
          <button
            className="btn"
            disabled={!inRange.length && !(range === "all" && closedN)}
            onBlur={() => setArmed(false)}
            onClick={() => {
              // clearing everything asks once more; the shorter ones only have Undo
              if (range === "all" && !armed) return setArmed(true);
              useApp.getState().clearHistory(range);
              setArmed(false);
            }}
          >
            <Icon name="trash" /> {armed ? "Press again to clear" : range === "all" ? "Clear all" : `Clear ${RANGES.find((r) => r.range === range)!.label.toLowerCase()}`}
          </button>
        </PageHead>
        <label className="srch">
          <Icon name="search" />
          <input value={q} onChange={(e) => (setQ(e.target.value), setLimit(STEP))} placeholder="Search history, or site:example.com" aria-label="Search history" spellCheck={false} />
        </label>
        <Segmented fill label="Show" value={range} onChange={(v) => (setRange(v), setArmed(false), setLimit(STEP))} options={RANGES.map((r) => ({ value: r.range, label: r.label }))} />
        {chosen.length > 0 && (
          <div className="hist-pick" role="group" aria-label="Selected pages">
            <b>{chosen.length} selected</b>
            <div className="bgroup">
              <button className="btn" onClick={() => (chosen.slice(0, 20).forEach((h) => void useApp.getState().newTab({ url: h.url, title: h.title, background: true })), setPicked(new Set()))}>
                <Icon name="external" /> {chosen.length > 20 ? "Open the first 20" : "Open in tabs"}
              </button>
              <button className="btn" onClick={() => forget(chosen)}><Icon name="trash" /> Remove</button>
              <button className="btn" onClick={() => setPicked(new Set())}>Cancel</button>
            </div>
          </div>
        )}
        {!needle && range === "all" && <RecentlyClosed />}
        {!shown.length ? (
          <div className="card">
            <div className="empty">
              <div className="glyph"><Icon name="history" /></div>
              <b>{needle ? "No matches" : range === "all" ? "No history yet" : "Nothing from this time"}</b>
              {needle ? "Try another word." : range !== "all" ? "Choose Everything to see older pages." : record ? "Pages you visit will show up here." : "History is off, so nothing is being saved."}
            </div>
          </div>
        ) : (
          [...days].map(([day, rows]) => (
            <section key={day} aria-label={day}>
              <div className="sec2">{day}</div>
              <div className="card">
                {rows.map((h) => (
                  <ListRow
                    key={h.url}
                    className={`hrow${picked.has(h.url) ? " picked" : ""}`}
                    mark={
                      <>
                        <Favicon letter={h.title || hostOf(h.url)} />
                        <input type="checkbox" className="hpick" checked={picked.has(h.url)} aria-label={`Select ${h.title || h.url}`} onChange={(e) => pick(h.url, e.target.checked)} />
                      </>
                    }
                    title={h.title || hostOf(h.url)}
                    meta={hostOf(h.url)}
                    tip={displayUrl(h.url)}
                    aside={new Date(h.ts).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}
                    onOpen={() => useApp.getState().openUrl(h.url, { newTab: true })}
                  >
                    <button className="ib" title="More from this site" aria-label={`More from ${hostOf(h.url)}`} onClick={() => (setQ(`site:${hostOf(h.url)}`), setLimit(STEP))}>
                      <Icon name="search" />
                    </button>
                    <button className="ib" title="Remove" aria-label={`Remove ${h.title || h.url}`} onClick={() => forget([h])}>
                      <Icon name="close" />
                    </button>
                  </ListRow>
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
