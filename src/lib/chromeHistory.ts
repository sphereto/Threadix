// Brings in history from Chrome or Edge (their "History" file is an SQLite database).
import type { HistoryEntry } from "../types";
import { frecency } from "./omnibox.ts";
import { readTable } from "./sqlite.ts";

/** Chrome counts microseconds from 1601; we count milliseconds from 1970. */
const toMs = (chrome: number) => Math.round(chrome / 1000) - 11_644_473_600_000;

export function parseChromeHistory(file: Uint8Array): HistoryEntry[] {
  const { columns, rows } = readTable(file, "urls");
  const at = (name: string) => columns.indexOf(name);
  const [url, title, visits, typed, last, hidden] = ["url", "title", "visit_count", "typed_count", "last_visit_time", "hidden"].map(at);
  if (url < 0 || last < 0) throw new Error("No browsing history in that file.");
  const out: HistoryEntry[] = [];
  for (const r of rows) {
    const address = String(r[url] ?? "");
    if (!/^https?:\/\//i.test(address) || address.length > 2000 || r[hidden]) continue;
    out.push({
      url: address,
      title: String(r[title] ?? "").slice(0, 300) || address,
      ts: toMs(Number(r[last]) || 0),
      // addresses typed by hand are the ones to complete first
      visits: Math.max(1, Number(r[visits]) || 0) + 2 * (Number(r[typed]) || 0),
    });
  }
  return out;
}

/** Joins the two lists, keeps the `cap` most used, and returns them newest first. */
export function mergeHistory(mine: HistoryEntry[], theirs: HistoryEntry[], cap: number, now = Date.now()): HistoryEntry[] {
  const byUrl = new Map<string, HistoryEntry>();
  for (const h of [...theirs, ...mine]) {
    const had = byUrl.get(h.url);
    // the same file imported twice must not double the counts
    byUrl.set(h.url, had ? { url: h.url, title: h.title || had.title, ts: Math.max(h.ts, had.ts), visits: Math.max(h.visits, had.visits) } : h);
  }
  return [...byUrl.values()]
    .sort((a, b) => frecency(b, now) - frecency(a, now) || b.ts - a.ts)
    .slice(0, cap)
    .sort((a, b) => b.ts - a.ts);
}
