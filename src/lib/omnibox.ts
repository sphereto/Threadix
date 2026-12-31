// Address bar matching: inline completion, ranking of visited pages, and what may be sent out
// to fetch search suggestions. No state and no drawing here, so it can be tested on its own.
import type { Bookmark, EngineId, HistoryEntry } from "../types";
import { resolveInput } from "./url.ts";

export interface Completion {
  /** what the box shows; always starts with the typed text */
  text: string;
  url: string;
  title: string;
}

const DAY = 86_400_000;

/** Often and recently visited pages come first. */
export function frecency(h: HistoryEntry, now = Date.now()): number {
  const age = (now - h.ts) / DAY;
  const weight = age < 4 ? 100 : age < 14 ? 70 : age < 31 ? 50 : age < 90 ? 30 : 10;
  return Math.max(1, h.visits) * weight;
}

const bare = (url: string) => url.replace(/^https?:\/\//i, "").replace(/^www\./i, "");

/** Like Chrome: a few letters of a visited site fill in the rest of its address. */
export function inlineCompletion(typed: string, history: HistoryEntry[], bookmarks: Bookmark[], now = Date.now()): Completion | null {
  const q = typed.toLowerCase();
  if (!q || /\s/.test(q) || q.includes("://")) return null;
  const deep = q.includes("/");
  const found = new Map<string, { score: number; best: number; url: string; title: string; text: string }>();
  const offer = (url: string, title: string, score: number) => {
    if (!/^https?:\/\//i.test(url)) return;
    let parsed: URL;
    try {
      parsed = new URL(url);
    } catch {
      return;
    }
    const host = parsed.host.replace(/^www\./, "");
    const text = deep ? bare(url) : host;
    if (!text.toLowerCase().startsWith(q) || (deep && text.length === q.length)) return;
    const root = !deep && parsed.pathname === "/" && !parsed.search;
    const had = found.get(text.toLowerCase());
    const entry = had ?? { score: 0, best: -1, url: deep ? url : parsed.origin + "/", title: "", text };
    entry.score += score;
    // the address comes from the most used page of the site (it may be http, or on www)
    if (score > entry.best) {
      entry.best = score;
      entry.url = deep ? url : parsed.origin + "/";
    }
    if (root || deep) entry.title = title;
    found.set(text.toLowerCase(), entry);
  };
  for (const h of history) offer(h.url, h.title, frecency(h, now));
  for (const b of bookmarks) offer(b.url, b.title, 140);
  let top: (Completion & { score: number }) | null = null;
  for (const e of found.values()) {
    if (!top || e.score > top.score) top = { text: typed + e.text.slice(typed.length), url: e.url, title: e.title, score: e.score };
  }
  return top && { text: top.text, url: top.url, title: top.title };
}

/** Visited pages that contain every typed word, best first. */
export function matchHistory(query: string, history: HistoryEntry[], limit: number, now = Date.now()): HistoryEntry[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return [];
  return history
    .filter((h) => {
      const hay = `${h.title} ${bare(h.url)}`.toLowerCase();
      return words.every((w) => hay.includes(w));
    })
    .sort((a, b) => frecency(b, now) - frecency(a, now))
    .slice(0, limit);
}

/**
 * Whether typed text may be sent to the suggestion service. Addresses, paths, e-mail addresses
 * and long pasted text stay on this computer.
 */
export function maySuggest(typed: string, engine: EngineId): boolean {
  const t = typed.trim();
  if (!t || t.length > 120 || t.includes("://") || t.includes("@")) return false;
  if (!/\s/.test(t) && (t.includes("/") || t.includes("\\"))) return false;
  return resolveInput(t, engine)?.type === "search";
}

export type Scope = "tabs" | "bookmarks" | "history";
export const SCOPES: { scope: Scope; hint: string }[] = [
  { scope: "tabs", hint: "Search your open tabs" },
  { scope: "bookmarks", hint: "Search your bookmarks" },
  { scope: "history", hint: "Search the pages you visited" },
];

/** "@history invoice" looks only there. `words` is empty while just the place has been typed. */
export function scopeOf(typed: string): { scope: Scope; words: string[] } | null {
  const m = /^@(tab|bookmark|history)(s?)(?:\s+(.*))?$/i.exec(typed.trimStart());
  if (!m || (m[1].toLowerCase() === "history" && m[2])) return null;
  const name = m[1].toLowerCase();
  return { scope: name === "history" ? "history" : name === "tab" ? "tabs" : "bookmarks", words: (m[3] ?? "").toLowerCase().split(/\s+/).filter(Boolean) };
}

export const hasWords = (text: string, words: string[]) => {
  const hay = text.toLowerCase();
  return words.every((w) => hay.includes(w));
};
