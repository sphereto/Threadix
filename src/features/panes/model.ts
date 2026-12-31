/**
 * Pure helpers that connect the Workspace of docs/plan/CONTRACT.md to the interface's own tab model.
 * No DOM, no store: these are unit-tested in model.test.ts.
 */
import type { Isolated, Workspace } from "../../lib/ws-types.ts";
import { hostOf, resolveInput, titleFromUrl } from "../../lib/url.ts";
import type { EngineId, Tab, TabKind } from "../../types.ts";

export const NEWTAB_URL = "threadix://newtab";
/** Limits from crates/storage (CONTRACT.md). The backend enforces them; the interface only explains them. */
export const LIMITS = { tabs: 60, isolated: 12, panes: 6 } as const;

/** The interface's page kind for a workspace URL. */
export function kindFromWsUrl(url: string): TabKind {
  switch (url) {
    case "threadix://settings": return "settings";
    case "threadix://downloads": return "downloads";
    case "threadix://history": return "history";
    case "threadix://extensions": return "extensions";
    case "threadix://overview": return "overview";
    case "threadix://newtab": return "newtab";
    default: return /^https?:\/\//i.test(url) || url === "about:blank" ? "web" : url.startsWith("threadix://") ? "newtab" : "web";
  }
}

/** The workspace URL to store for a page. Internal pages keep no address in the interface's own tab. */
export function wsUrlFor(kind: TabKind, url: string): string {
  switch (kind) {
    case "settings": return "threadix://settings";
    case "downloads": return "threadix://downloads";
    case "history": return "threadix://history";
    case "extensions": return "threadix://extensions";
    case "overview": return "threadix://overview";
    case "web": return url || NEWTAB_URL;
    default: return NEWTAB_URL;
  }
}

export function defaultTitleFor(kind: TabKind, url: string): string {
  switch (kind) {
    case "newtab": return "New Tab";
    case "settings": return "Settings";
    case "downloads": return "Downloads";
    case "history": return "History";
    case "extensions": return "Extensions";
    case "overview": return "Overview";
    default: return titleFromUrl(url) || "New Tab";
  }
}

/** A New Tab page nobody has typed into yet. Typing an address there fills it instead of leaving a blank tab behind. */
export const isBlankNewTab = (t: Pick<Tab, "kind">): boolean => t.kind === "newtab";

/**
 * Rebuild the interface's tabs from a workspace. The backend decides which tabs exist and in what order;
 * the interface keeps what it knows about a tab it already has (address, title, spinner, favicon).
 */
export function mergeTabs(prev: readonly Tab[], w: Workspace): Tab[] {
  const known = new Map(prev.map((t) => [t.id, t]));
  return w.tabs.map((wt) => {
    const old = known.get(wt.id);
    if (old) return old;
    const kind = kindFromWsUrl(wt.url);
    return {
      id: wt.id,
      kind,
      url: kind === "web" ? wt.url : "",
      title: wt.title || defaultTitleFor(kind, wt.url),
      loading: false,
      canBack: false,
      canFwd: false,
    };
  });
}

export function activeIdOf(w: Workspace, tabs: readonly Tab[]): string {
  return w.activeTab && tabs.some((t) => t.id === w.activeTab) ? w.activeTab : (tabs[0]?.id ?? "");
}

/** Open panes as sessions, in the order they were opened. Ids that no longer exist are skipped. */
/** The sessions on the toolbar: those of the shown profile. */
export function profileSessions(w: Pick<Workspace, "isolated" | "activeProfile">): Isolated[] {
  return w.isolated.filter((s) => s.profileId === w.activeProfile);
}

export function openSessions(w: Pick<Workspace, "isolated" | "panes">): Isolated[] {
  return w.panes.map((id) => w.isolated.find((s) => s.id === id)).filter((s): s is Isolated => !!s);
}

/** Which open panes receive a broadcast prompt: every open pane the person has not switched off. */
export function broadcastTargets(panes: readonly string[], off: readonly string[]): string[] {
  return panes.filter((id) => !off.includes(id));
}

/** Move an item in a list the way the backend's `tab_move` and `isolated_move` do. Returns a new list. */
export function moveItem<T extends { id: string }>(list: readonly T[], id: string, to: number): T[] {
  const out = list.slice();
  const from = out.findIndex((x) => x.id === id);
  if (from < 0) return out;
  const [item] = out.splice(from, 1);
  out.splice(Math.max(0, Math.min(to, out.length)), 0, item);
  return out;
}

export type AddressCheck = { ok: true; url: string } | { ok: false; reason: string };

/** A session needs a web address. Plain words would become a search page, which is not what a chip is for. */
export function checkSessionAddress(input: string, engine: EngineId): AddressCheck {
  const r = resolveInput(input, engine);
  if (!r) return { ok: false, reason: "Enter a web address." };
  if (r.type !== "url" || !/^https?:\/\//i.test(r.url)) return { ok: false, reason: "Enter a web address such as claude.ai." };
  return { ok: true, url: r.url };
}

/** Same site, ignoring `www.` and the path: used to avoid adding a second chip for a site that already has one. */
export const sameSite = (a: string, b: string): boolean => !!hostOf(a) && hostOf(a) === hostOf(b);

/* ───────── one-time import of tabs from the M1 interface (kv key `app`) ───────── */

export interface LegacyTab {
  id?: string;
  kind?: string;
  url?: string;
  title?: string;
  ws?: { panes?: { provider?: string }[] };
}
export interface LegacySaved {
  tabs?: LegacyTab[];
  activeId?: string;
}
export interface LegacyPlan {
  /** web addresses to open as tabs, in order */
  tabs: string[];
  /** index into `tabs` to activate, or -1 */
  active: number;
  /** provider ids seen in M1 workstation tabs; each becomes an isolated session (a chip) */
  providers: string[];
}

/** A workspace nobody has used yet: one blank tab, no sessions, no panes. */
export function isFreshWorkspace(w: Workspace): boolean {
  return w.tabs.length === 1 && w.tabs[0].url === NEWTAB_URL && w.isolated.length === 0 && w.panes.length === 0;
}

/**
 * What to bring over from the M1 interface the first time the sessions interface starts. Only on a fresh
 * workspace, so it can never duplicate tabs. Returns null when there is nothing to import.
 */
export function planLegacyImport(saved: LegacySaved | null | undefined, w: Workspace, o: { tabs: boolean } = { tabs: true }): LegacyPlan | null {
  if (!saved || !Array.isArray(saved.tabs) || !isFreshWorkspace(w)) return null;
  const tabs: string[] = [];
  let active = -1;
  const providers: string[] = [];
  for (const t of saved.tabs) {
    if (!t) continue;
    if (t.kind === "web" && typeof t.url === "string" && /^https?:\/\//i.test(t.url) && o.tabs) {
      if (t.id && t.id === saved.activeId) active = tabs.length;
      tabs.push(t.url);
    } else if (t.kind === "workstation") {
      for (const p of t.ws?.panes ?? []) if (p?.provider && !providers.includes(p.provider)) providers.push(p.provider);
    }
  }
  if (tabs.length === 0 && providers.length === 0) return null;
  return { tabs, active, providers };
}

/** Pinned tabs stay in front of the others, wherever a tab is dropped. */
export function clampToPins(tabs: readonly Pick<Tab, "id" | "pinned">[], id: string, to: number): number {
  const others = tabs.filter((t) => t.id !== id);
  const pins = others.filter((t) => t.pinned).length;
  return tabs.find((t) => t.id === id)?.pinned ? Math.max(0, Math.min(to, pins)) : Math.max(pins, Math.min(to, others.length));
}
