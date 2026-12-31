import type { HistoryEntry } from "../types.ts";
import { hostOf } from "./url.ts";

export type Range = "hour" | "today" | "week" | "all";
export const RANGES: { range: Range; label: string }[] = [
  { range: "all", label: "Everything" },
  { range: "hour", label: "Last hour" },
  { range: "today", label: "Today" },
  { range: "week", label: "Last 7 days" },
];

/** Where a range starts. */
export function since(range: Range, now = Date.now()): number {
  if (range === "all") return -Infinity;
  if (range === "today") return new Date(now).setHours(0, 0, 0, 0);
  return now - (range === "hour" ? 3_600_000 : 7 * 86_400_000);
}

/** Every word must appear. `site:name` keeps one site and the sites under it. */
export function searchHistory(all: HistoryEntry[], query: string): HistoryEntry[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const sites = words.filter((w) => w.startsWith("site:")).map((w) => w.slice(5).replace(/^www\./, "")).filter(Boolean);
  const plain = words.filter((w) => !w.startsWith("site:"));
  return all
    .filter((h) => {
      const host = hostOf(h.url);
      if (!sites.every((s) => host === s || host.endsWith("." + s))) return false;
      const hay = `${h.title} ${h.url}`.toLowerCase();
      return plain.every((w) => hay.includes(w));
    })
    .sort((a, b) => b.ts - a.ts);
}

/** Puts removed pages back. One visited again meanwhile keeps its newer visit. */
export function putBack(now: HistoryEntry[], removed: HistoryEntry[], cap: number): HistoryEntry[] {
  const have = new Set(now.map((h) => h.url));
  return [...now, ...removed.filter((h) => !have.has(h.url))].sort((a, b) => b.ts - a.ts).slice(0, cap);
}
