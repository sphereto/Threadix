import type { EngineId, TabKind } from "../types";

export const ENGINES: Record<EngineId, { name: string; url: string }> = {
  duckduckgo: { name: "DuckDuckGo", url: "https://duckduckgo.com/?q=%s" },
  brave: { name: "Brave Search", url: "https://search.brave.com/search?q=%s" },
  google: { name: "Google", url: "https://www.google.com/search?q=%s" },
  bing: { name: "Bing", url: "https://www.bing.com/search?q=%s" },
};

export const INTERNAL: Record<string, TabKind> = {
  "threadix://settings": "settings",
  "threadix://downloads": "downloads",
  "threadix://history": "history",
  "threadix://extensions": "extensions",
  "threadix://overview": "overview",
  "threadix://workstation": "workstation",
  "threadix://newtab": "newtab",
  // what hands used to Chrome type
  "chrome://settings": "settings",
  "chrome://history": "history",
  "chrome://downloads": "downloads",
  "chrome://extensions": "extensions",
  "chrome://newtab": "newtab",
  "chrome://about": "overview",
};

export const internalUrlFor = (kind: TabKind): string =>
  kind === "web" ? "" : kind === "newtab" ? "" : `threadix://${kind}`;

export type Resolved =
  | { type: "url"; url: string }
  | { type: "search"; url: string; query: string }
  | { type: "internal"; kind: TabKind };

const HOST_RE = /^(?:[a-z0-9](?:[a-z0-9-]*[a-z0-9])?\.)+(?:[a-z]{2,}|xn--[a-z0-9-]+)(?::\d{1,5})?(?:[/?#].*)?$/i;
const LOCAL_RE = /^(?:localhost|\d{1,3}(?:\.\d{1,3}){3}|\[[0-9a-f:]+\])(?::\d{1,5})?(?:[/?#].*)?$/i;

export function searchUrl(query: string, engine: EngineId): string {
  return ENGINES[engine].url.replace("%s", encodeURIComponent(query));
}

export function resolveInput(raw: string, engine: EngineId): Resolved | null {
  const text = raw.trim();
  if (!text) return null;
  const lower = text.toLowerCase();
  const page = lower.replace(/\/+$/, "");
  if (INTERNAL[page]) return { type: "internal", kind: INTERNAL[page] };
  if (/^[a-z][a-z0-9+.-]*:\/\//i.test(text)) {
    if (/^https?:\/\//i.test(text)) return { type: "url", url: normalize(text) };
    return { type: "search", url: searchUrl(text, engine), query: text };
  }
  if (lower === "about:blank") return { type: "url", url: "about:blank" };
  if (!/\s/.test(text)) {
    if (LOCAL_RE.test(text)) return { type: "url", url: normalize("http://" + text) };
    if (HOST_RE.test(text)) return { type: "url", url: normalize("https://" + text) };
  }
  return { type: "search", url: searchUrl(text, engine), query: text };
}

function normalize(u: string): string {
  try {
    return new URL(u).toString();
  } catch {
    return u;
  }
}

export function isWebUrl(u: string): boolean {
  return /^https?:\/\//i.test(u);
}

export function hostOf(u: string): string {
  try {
    return new URL(u).hostname.replace(/^www\./, "");
  } catch {
    return "";
  }
}

/** "https://www.claude.ai/chat/abc?x=1" → { host: "claude.ai", rest: "/chat/abc?x=1" } */
export function splitUrl(u: string): { host: string; rest: string } {
  try {
    const p = new URL(u);
    const rest = (p.pathname === "/" ? "" : p.pathname) + p.search + p.hash;
    return { host: p.host.replace(/^www\./, ""), rest };
  } catch {
    return { host: u, rest: "" };
  }
}

export function displayUrl(u: string): string {
  const { host, rest } = splitUrl(u);
  return host + rest;
}

export function titleFromUrl(u: string): string {
  return hostOf(u) || u;
}

/** Stable pastel-ish colour for a hostname — used when a site has no favicon yet. */
export function hostColor(host: string): string {
  let h = 0;
  for (let i = 0; i < host.length; i++) h = (h * 31 + host.charCodeAt(i)) >>> 0;
  return `hsl(${h % 360} 42% 62%)`;
}
