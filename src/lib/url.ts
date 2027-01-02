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

// letters of any alphabet: münchen.de is an address too
const HOST_RE = /^(?:[\p{L}\p{N}](?:[\p{L}\p{N}\p{M}-]*[\p{L}\p{N}\p{M}])?\.)+(\p{L}[\p{L}\p{M}]+|xn--[a-z0-9-]+)(:\d{1,5})?([/?#].*)?$/iu;
const LOCAL_RE = /^(?:localhost|(?:(?:25[0-5]|2[0-4]\d|1?\d?\d)(?:\.(?!$|[:/?#])|(?=$|[:/?#]))){4}|\[[0-9a-f:.]+\])(?::\d{1,5})?(?:[/?#].*)?$/i;
/** Names that only exist on your own network, where hardly anything has a certificate. */
const OWN_RE = /^(?:[a-z0-9](?:[a-z0-9-]*[a-z0-9])?\.)+(?:local|localhost)(?::\d{1,5})?(?:[/?#].*)?$/i;
/** A machine on your own network, by its bare name: only with a port or a slash at the end, as in Chrome. */
const NEARBY_RE = /^[a-z](?:[a-z0-9-]*[a-z0-9])?(?::\d{2,5}(?:[/?#].*)?|\/)$/i;
/** Endings of files, not of sites. "notes.txt" is something to search for, "notes.txt/a" is not. */
const FILE_ENDINGS = new Set("txt js mjs ts tsx jsx json xml yml yaml toml ini css scss html htm php cpp hpp java kt csv tsv log doc docx xls xlsx ppt pptx pdf png jpg jpeg gif svg webp bmp ico mp3 wav flac mkv avi exe msi dll bat dmg iso rar gz tar bak tmp cfg conf lock wasm ipynb".split(" "));
/** A file on this computer, or a script: not a place to go, and nobody else's business, so not a search either. */
const HERE_RE = /^(?:(?:file|javascript|vbscript|data|blob):\S|[a-z]:[\\/]|\\\\[^\s\\])/i;
/** "@bing cats": this one search, somewhere else. */
const ENGINE_RE = /^@(google|bing|brave|duckduckgo|ddg)\s+(\S.*)$/i;

export function searchUrl(query: string, engine: EngineId): string {
  // half of a two-part character (a cut emoji) cannot be written into an address
  const whole = query.replace(/[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]/g, "\uFFFD");
  return ENGINES[engine].url.replace("%s", () => encodeURIComponent(whole));
}

/** `null`: nothing to go to. */
export function resolveInput(raw: string, engine: EngineId): Resolved | null {
  const text = raw.trim();
  if (!text) return null;
  if (HERE_RE.test(text)) return null;
  const lower = text.toLowerCase();
  const page = lower.replace(/\/+$/, "");
  if (Object.keys(INTERNAL).includes(page)) return { type: "internal", kind: INTERNAL[page] };
  if (/^[a-z][a-z0-9+.-]*:\/\//i.test(text)) {
    if (/^https?:\/\//i.test(text)) return { type: "url", url: normalize(text) };
    return { type: "search", url: searchUrl(text, engine), query: text };
  }
  const elsewhere = ENGINE_RE.exec(text);
  if (elsewhere) {
    const name = elsewhere[1].toLowerCase();
    return { type: "search", url: searchUrl(elsewhere[2], name === "ddg" ? "duckduckgo" : (name as EngineId)), query: elsewhere[2] };
  }
  if (lower === "about:blank") return { type: "url", url: "about:blank" };
  if (!/\s/.test(text)) {
    if (LOCAL_RE.test(text) || OWN_RE.test(text)) return { type: "url", url: normalize("http://" + text) };
    const site = HOST_RE.exec(text);
    if (site && (site[2] || site[3] || !FILE_ENDINGS.has(site[1].toLowerCase()))) return { type: "url", url: normalize("https://" + text) };
    if (NEARBY_RE.test(text)) return { type: "url", url: normalize("http://" + text) };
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

export function sameOrigin(a: string, b: string | undefined): boolean {
  try {
    return !!b && new URL(a).origin === new URL(b).origin;
  } catch {
    return false;
  }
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
