import { create } from "zustand";
import { call } from "../lib/tauri";
import { dayKey, uid } from "../lib/format";
import { INTERNAL, hostOf, isWebUrl, resolveInput, titleFromUrl, internalUrlFor } from "../lib/url";
import { PROVIDERS, providerById, providerForUrl } from "../lib/providers";
import { getSettings } from "./settings";
import { closeViews, hasView, navigateView, tabLabel, paneLabel } from "./native";
import type {
  Bookmark, ClosedTab, DayUsage, HistoryEntry, Notice, Pane, Shortcut, Tab, TabKind, WorkstationState,
} from "../types";

const MAX_HISTORY = 3000;
const MAX_NOTICES = 30;
const MAX_CLOSED = 20;

export interface Persisted {
  tabs: Tab[];
  activeId: string;
  closed: ClosedTab[];
  bookmarks: Bookmark[];
  history: HistoryEntry[];
  notices: Notice[];
  usage: Record<string, DayUsage>;
  shortcuts: Shortcut[];
}

export const DEFAULT_BOOKMARKS: Bookmark[] = [
  { id: "b-claude", title: "Claude.ai", url: "https://claude.ai/new", color: "#d4a27f" },
  { id: "b-chatgpt", title: "ChatGPT.com", url: "https://chatgpt.com/", color: "#7fd1b0" },
  { id: "b-gemini", title: "Gemini", url: "https://gemini.google.com/app", color: "#9aa8ff" },
  { id: "b-perplexity", title: "Perplexity", url: "https://www.perplexity.ai/", color: "#6fc3d6" },
];

export const DEFAULT_SHORTCUTS: Shortcut[] = [
  { id: "s-news", title: "News", url: "https://news.google.com" },
  { id: "s-videos", title: "Videos", url: "https://www.youtube.com" },
  { id: "s-maps", title: "Maps", url: "https://www.openstreetmap.org" },
];

export function makeTab(kind: TabKind = "newtab", url = "", title?: string): Tab {
  return {
    id: uid(6),
    kind,
    url,
    title: title ?? defaultTitle(kind, url),
    loading: false,
    canBack: false,
    canFwd: false,
  };
}

function defaultTitle(kind: TabKind, url: string): string {
  switch (kind) {
    case "newtab": return "New Tab";
    case "settings": return "Settings";
    case "downloads": return "Downloads";
    case "workstation": return "AI workstation";
    default: return titleFromUrl(url) || "New Tab";
  }
}

export function makeWorkstation(count: number, providerIds?: string[]): WorkstationState {
  const ids = providerIds ?? PROVIDERS.slice(0, count).map((p) => p.id);
  return {
    panes: ids.slice(0, 4).map((id) => {
      const p = providerById(id)!;
      return { id: uid(4), provider: id, url: p.url, w: 1 };
    }),
    draft: "",
    off: [],
  };
}

interface Omnibox {
  focused: boolean;
  value: string;
  /** user typed since focus (suggestions appear only then) */
  dirty: boolean;
  sel: number;
}

export interface AppState extends Persisted {
  ready: boolean;
  omni: Omnibox;
  omniNonce: number;
  /** bumps when a native page view should grab keyboard focus */
  pageFocusNonce: number;
  blockers: string[];
  online: boolean; // main window focused
  mockOverlay: { view: string; x: number; y: number; payload?: unknown } | null;

  init(p: Partial<Persisted> | null, startup: "restore" | "newtab"): void;
  activeTab(): Tab;

  newTab(o?: { kind?: TabKind; url?: string; background?: boolean; focusOmni?: boolean; title?: string; ws?: WorkstationState }): string;
  activate(id: string): void;
  closeTab(id: string): void;
  reopenClosed(): void;
  moveTab(id: string, toIndex: number): void;
  cycle(delta: number): void;
  selectNth(n: number): void;
  patchTab(id: string, patch: Partial<Tab>): void;

  navigate(tabId: string, input: string): void;
  openUrl(url: string, o?: { newTab?: boolean; background?: boolean }): void;
  openInternal(kind: Exclude<TabKind, "web" | "newtab">, section?: string): void;
  goHistory(delta: -1 | 1): void;
  reload(): void;

  openWorkstation(providerIds?: string[]): void;
  addPane(tabId: string, providerId: string): void;
  removePane(tabId: string, paneId: string): void;
  setPaneWeights(tabId: string, weights: Record<string, number>): void;
  setDraft(tabId: string, draft: string): void;
  togglePaneInBroadcast(tabId: string, paneId: string): void;
  patchPane(tabId: string, paneId: string, patch: Partial<Pane>): void;

  toggleBookmark(url?: string, title?: string): void;
  removeBookmark(id: string): void;
  addShortcut(title: string, url: string): void;
  removeShortcut(id: string): void;

  recordVisit(url: string, title: string): void;
  notify(n: Omit<Notice, "id" | "ts">): void;
  dismissNotice(id: string): void;
  addUsage(seconds: number, trackers: number): void;

  setOmni(p: Partial<Omnibox>): void;
  focusOmnibox(): void;
  setBlocker(key: string, on: boolean): void;
}

export const useApp = create<AppState>((set, get) => ({
  tabs: [makeTab()],
  activeId: "",
  closed: [],
  bookmarks: DEFAULT_BOOKMARKS,
  history: [],
  notices: [],
  usage: {},
  shortcuts: DEFAULT_SHORTCUTS,
  ready: false,
  omni: { focused: false, value: "", dirty: false, sel: 0 },
  omniNonce: 0,
  pageFocusNonce: 0,
  blockers: [],
  online: true,
  mockOverlay: null,

  init(p, startup) {
    const base = p ?? {};
    let tabs = (base.tabs ?? []).filter((t) => t && t.id).map((t) => ({ ...t, loading: false }));
    let activeId = base.activeId ?? "";
    if (startup === "newtab" || tabs.length === 0) {
      const t = makeTab();
      tabs = [t];
      activeId = t.id;
    }
    if (!tabs.some((t) => t.id === activeId)) activeId = tabs[0].id;
    set({
      tabs,
      activeId,
      closed: base.closed ?? [],
      bookmarks: base.bookmarks ?? DEFAULT_BOOKMARKS,
      history: base.history ?? [],
      notices: base.notices ?? [],
      usage: base.usage ?? {},
      shortcuts: base.shortcuts ?? DEFAULT_SHORTCUTS,
      ready: true,
    });
  },

  activeTab() {
    const s = get();
    return s.tabs.find((t) => t.id === s.activeId) ?? s.tabs[0];
  },

  newTab(o = {}) {
    const kind = o.kind ?? (o.url ? "web" : "newtab");
    const tab = makeTab(kind, o.url ?? "", o.title);
    if (kind === "workstation") tab.ws = o.ws ?? makeWorkstation(getSettings().paneCount);
    set((s) => {
      const i = s.tabs.findIndex((t) => t.id === s.activeId);
      const tabs = [...s.tabs];
      // background tabs open right after the active one; foreground tabs too (browser convention)
      tabs.splice(i + 1, 0, tab);
      return { tabs, activeId: o.background ? s.activeId : tab.id };
    });
    if (!o.background) {
      if (kind === "newtab" || o.focusOmni) get().focusOmnibox();
      else set((s) => ({ pageFocusNonce: s.pageFocusNonce + 1 }));
    }
    return tab.id;
  },

  activate(id) {
    if (get().activeId === id) return;
    set((s) => ({ activeId: id, pageFocusNonce: s.pageFocusNonce + 1, omni: { ...s.omni, focused: false, dirty: false } }));
    if (get().tabs.find((t) => t.id === id)?.kind === "newtab") get().focusOmnibox();
  },

  closeTab(id) {
    const s = get();
    const i = s.tabs.findIndex((t) => t.id === id);
    if (i < 0) return;
    const tab = s.tabs[i];
    if (tab.kind !== "newtab") {
      const entry: ClosedTab = { kind: tab.kind, url: tab.url, title: tab.title, ws: tab.ws };
      set({ closed: [entry, ...s.closed].slice(0, MAX_CLOSED) });
    }
    closeViews(tab);
    let tabs = s.tabs.filter((t) => t.id !== id);
    let activeId = s.activeId;
    if (tabs.length === 0) {
      const t = makeTab();
      tabs = [t];
      activeId = t.id;
      set({ tabs, activeId });
      get().focusOmnibox();
      return;
    }
    if (activeId === id) activeId = (tabs[i] ?? tabs[i - 1]).id;
    set((st) => ({ tabs, activeId, pageFocusNonce: st.pageFocusNonce + 1 }));
    if (get().activeTab().kind === "newtab") get().focusOmnibox();
  },

  reopenClosed() {
    const [last, ...rest] = get().closed;
    if (!last) return;
    set({ closed: rest });
    get().newTab({ kind: last.kind, url: last.url, title: last.title, ws: last.ws });
  },

  moveTab(id, toIndex) {
    set((s) => {
      const from = s.tabs.findIndex((t) => t.id === id);
      if (from < 0 || from === toIndex) return s;
      const tabs = [...s.tabs];
      const [t] = tabs.splice(from, 1);
      tabs.splice(Math.max(0, Math.min(tabs.length, toIndex)), 0, t);
      return { tabs };
    });
  },

  cycle(delta) {
    const { tabs, activeId } = get();
    const i = tabs.findIndex((t) => t.id === activeId);
    get().activate(tabs[(i + delta + tabs.length) % tabs.length].id);
  },

  selectNth(n) {
    const { tabs } = get();
    get().activate((n >= 9 ? tabs[tabs.length - 1] : tabs[n - 1] ?? tabs[tabs.length - 1]).id);
  },

  patchTab(id, patch) {
    set((s) => ({ tabs: s.tabs.map((t) => (t.id === id ? { ...t, ...patch } : t)) }));
  },

  navigate(tabId, input) {
    const s = get();
    const tab = s.tabs.find((t) => t.id === tabId);
    if (!tab) return;
    const r = resolveInput(input, getSettings().searchEngine);
    if (!r) return;
    set((st) => ({ omni: { ...st.omni, focused: false, dirty: false, value: "" } }));
    if (r.type === "internal") {
      if (r.kind === "workstation") get().openWorkstation();
      else if (r.kind === "newtab") get().patchTab(tabId, { kind: "newtab", url: "", title: "New Tab", loading: false });
      else get().openInternal(r.kind as "settings" | "downloads");
      return;
    }
    const url = r.url;
    if (tab.kind === "workstation") {
      get().newTab({ url });
      return;
    }
    if (tab.kind === "web" && hasView(tabLabel(tab.id))) {
      get().patchTab(tabId, { url, loading: true, title: titleFromUrl(url) });
      void navigateView(tabLabel(tab.id), url);
    } else {
      // newtab / settings / downloads / not-yet-created web tab → becomes a web tab in place
      get().patchTab(tabId, { kind: "web", url, loading: true, title: titleFromUrl(url), favicon: undefined, canBack: false, canFwd: false });
    }
    set((st) => ({ pageFocusNonce: st.pageFocusNonce + 1 }));
    // A navigation that never produces a page-load event (blocked, invalid, offline) must not spin forever.
    setTimeout(() => {
      if (get().tabs.find((t) => t.id === tabId)?.loading) get().patchTab(tabId, { loading: false });
    }, 45_000);
  },

  openUrl(url, o = {}) {
    if (!isWebUrl(url)) return;
    const active = get().activeTab();
    if (o.newTab || active.kind === "workstation") get().newTab({ url, background: o.background });
    else get().navigate(active.id, url);
  },

  openInternal(kind, section) {
    const s = get();
    const existing = s.tabs.find((t) => t.kind === kind);
    if (existing) {
      if (section) get().patchTab(existing.id, { section });
      get().activate(existing.id);
      return;
    }
    const active = s.activeTab();
    if (active.kind === "newtab") {
      get().patchTab(active.id, { kind, url: internalUrlFor(kind), title: defaultTitle(kind, ""), section });
      return;
    }
    const id = get().newTab({ kind });
    if (section) get().patchTab(id, { section });
  },

  goHistory(delta) {
    const tab = get().activeTab();
    if (tab.kind === "web") void call("view_history", { label: tabLabel(tab.id), delta });
  },

  reload() {
    const tab = get().activeTab();
    if (tab.kind !== "web") return;
    if (tab.loading) void call("view_stop", { label: tabLabel(tab.id) });
    else void call("view_reload", { label: tabLabel(tab.id) });
  },

  openWorkstation(providerIds) {
    const s = get();
    const existing = s.tabs.find((t) => t.kind === "workstation");
    if (existing && !providerIds) {
      get().activate(existing.id);
      return;
    }
    const active = s.activeTab();
    const ws = makeWorkstation(getSettings().paneCount, providerIds);
    if (active.kind === "newtab") {
      get().patchTab(active.id, { kind: "workstation", title: "AI workstation", url: "", ws });
    } else {
      get().newTab({ kind: "workstation", ws });
    }
  },

  addPane(tabId, providerId) {
    const p = providerById(providerId);
    if (!p) return;
    set((s) => ({
      tabs: s.tabs.map((t) => {
        if (t.id !== tabId || !t.ws || t.ws.panes.length >= 4) return t;
        return { ...t, ws: { ...t.ws, panes: [...t.ws.panes, { id: uid(4), provider: providerId, url: p.url, w: 1 }] } };
      }),
    }));
  },

  removePane(tabId, paneId) {
    void call("view_close", { label: paneLabel(tabId, paneId) });
    set((s) => ({
      tabs: s.tabs.map((t) =>
        t.id === tabId && t.ws
          ? { ...t, ws: { ...t.ws, panes: t.ws.panes.filter((p) => p.id !== paneId), off: t.ws.off.filter((x) => x !== paneId) } }
          : t,
      ),
    }));
  },

  setPaneWeights(tabId, weights) {
    set((s) => ({
      tabs: s.tabs.map((t) =>
        t.id === tabId && t.ws ? { ...t, ws: { ...t.ws, panes: t.ws.panes.map((p) => ({ ...p, w: weights[p.id] ?? p.w })) } } : t,
      ),
    }));
  },

  setDraft(tabId, draft) {
    set((s) => ({ tabs: s.tabs.map((t) => (t.id === tabId && t.ws ? { ...t, ws: { ...t.ws, draft } } : t)) }));
  },

  togglePaneInBroadcast(tabId, paneId) {
    set((s) => ({
      tabs: s.tabs.map((t) => {
        if (t.id !== tabId || !t.ws) return t;
        const off = t.ws.off.includes(paneId) ? t.ws.off.filter((x) => x !== paneId) : [...t.ws.off, paneId];
        return { ...t, ws: { ...t.ws, off } };
      }),
    }));
  },

  patchPane(tabId, paneId, patch) {
    set((s) => ({
      tabs: s.tabs.map((t) =>
        t.id === tabId && t.ws ? { ...t, ws: { ...t.ws, panes: t.ws.panes.map((p) => (p.id === paneId ? { ...p, ...patch } : p)) } } : t,
      ),
    }));
  },

  toggleBookmark(url, title) {
    const tab = get().activeTab();
    const u = url ?? (tab.kind === "web" ? tab.url : "");
    if (!isWebUrl(u)) return;
    const norm = (x: string) => x.replace(/\/$/, "");
    const existing = get().bookmarks.find((b) => norm(b.url) === norm(u));
    if (existing) return get().removeBookmark(existing.id);
    const host = hostOf(u);
    const p = providerForUrl(u);
    const label = p ? (p.id === "claude" ? "Claude.ai" : p.id === "chatgpt" ? "ChatGPT.com" : p.name) : host;
    set((s) => ({ bookmarks: [...s.bookmarks, { id: uid(6), title: (title && title.length < 24 ? title : label) || label, url: u, color: p?.color }] }));
  },

  removeBookmark(id) {
    set((s) => ({ bookmarks: s.bookmarks.filter((b) => b.id !== id) }));
  },

  addShortcut(title, url) {
    const r = resolveInput(url, "duckduckgo");
    if (!r || r.type !== "url") return;
    set((s) => ({ shortcuts: [...s.shortcuts, { id: uid(6), title: title.trim() || hostOf(r.url), url: r.url }] }));
  },

  removeShortcut(id) {
    set((s) => ({ shortcuts: s.shortcuts.filter((x) => x.id !== id) }));
  },

  recordVisit(url, title) {
    if (!isWebUrl(url)) return;
    set((s) => {
      const now = Date.now();
      const i = s.history.findIndex((h) => h.url === url);
      let history: HistoryEntry[];
      if (i >= 0) {
        const h = s.history[i];
        // ignore rapid duplicate records (load + report for the same page)
        const bump = now - h.ts > 5000 ? 1 : 0;
        history = [{ ...h, title: title || h.title, ts: now, visits: h.visits + bump }, ...s.history.filter((_, j) => j !== i)];
      } else {
        history = [{ url, title: title || hostOf(url), ts: now, visits: 1 }, ...s.history];
      }
      return { history: history.slice(0, MAX_HISTORY) };
    });
  },

  notify(n) {
    set((s) => ({ notices: [{ ...n, id: uid(6), ts: Date.now() }, ...s.notices].slice(0, MAX_NOTICES) }));
  },

  dismissNotice(id) {
    set((s) => ({ notices: s.notices.filter((n) => n.id !== id) }));
  },

  addUsage(seconds, trackers) {
    const k = dayKey();
    set((s) => {
      const cur = s.usage[k] ?? { online: 0, trackers: 0 };
      const usage = { ...s.usage, [k]: { online: cur.online + seconds, trackers: cur.trackers + trackers } };
      const keys = Object.keys(usage).sort();
      while (keys.length > 35) delete usage[keys.shift()!];
      return { usage };
    });
  },

  setOmni(p) {
    set((s) => ({ omni: { ...s.omni, ...p } }));
  },
  focusOmnibox() {
    set((s) => ({ omniNonce: s.omniNonce + 1 }));
  },
  setBlocker(key, on) {
    set((s) => {
      const has = s.blockers.includes(key);
      if (on === has) return s;
      return { blockers: on ? [...s.blockers, key] : s.blockers.filter((k) => k !== key) };
    });
  },
}));

export function selectPersisted(s: AppState): Persisted {
  return {
    tabs: s.tabs.map((t) => ({ ...t, loading: false })),
    activeId: s.activeId,
    closed: s.closed,
    bookmarks: s.bookmarks,
    history: s.history,
    notices: s.notices,
    usage: s.usage,
    shortcuts: s.shortcuts,
  };
}

/** Debounced write of durable state into the Rust-owned data directory. */
export function startPersistence() {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let last = "";
  const flush = () => {
    const json = JSON.stringify(selectPersisted(useApp.getState()));
    if (json === last) return;
    last = json;
    void call("kv_set", { key: "app", value: json });
  };
  useApp.subscribe(() => {
    if (!useApp.getState().ready) return;
    clearTimeout(timer);
    timer = setTimeout(flush, 600);
  });
  window.addEventListener("beforeunload", flush);
}

export { INTERNAL };
