import { flushHome } from "./home";
import { dismissToast, messageOf, toast } from "../features/panes/toast";
import { useLock } from "../features/lock";
import { useProblems } from "../features/status/problems";
import { savedText } from "../lib/fit";
import { isPrivate } from "../lib/private";
import { create } from "zustand";
import { call } from "../lib/tauri";
import { dayKey, uid } from "../lib/format";
import { putBack, since, type Range } from "../lib/history";
import { INTERNAL, hostOf, isWebUrl, resolveInput, titleFromUrl } from "../lib/url";
import { providerForUrl } from "../lib/providers";
import type { Workspace } from "../lib/ws-types";
import { activeIdOf, clampToPins, defaultTitleFor, isBlankNewTab, mergeTabs, moveItem, wsUrlFor } from "../features/panes/model";
import { getSettings } from "./settings";
import { confirmClose } from "./leave";
import { hasView, navigateView, tabLabel } from "./native";
import { inTurn } from "./tabqueue";
import * as sessions from "./sessions";
import { runWs, tryWs } from "./wsrun";
import type { Bookmark, ClosedTab, DayUsage, HistoryEntry, Notice, Shortcut, Tab, TabKind } from "../types";

type InternalKind = Exclude<TabKind, "web" | "newtab" | "workstation">;
/** Tabs opened by one press. */
const MAX_AT_ONCE = 20;
export const MAX_HISTORY = 3000;
/** Longer addresses carry data, not a place to come back to. */
const MAX_VISIT_URL = 4096;
/** The counters change all the time and matter little: they alone are written out this often. */
const COUNTERS_EVERY = 5 * 60_000;
const MAX_NOTICES = 100;
const MAX_CLOSED = 50;

export interface Persisted {
  /** Mirror of the workspace's tabs, kept so T6 can import them once from kv `app` (CONTRACT.md, Migration). */
  tabs: Tab[];
  activeId: string;
  closed: ClosedTab[];
  bookmarks: Bookmark[];
  history: HistoryEntry[];
  notices: Notice[];
  usage: Record<string, DayUsage>;
  shortcuts: Shortcut[];
  /** the M1 tabs and workstation providers were already brought into the workspace */
  legacyImported?: boolean;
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

const EMPTY_WS: Workspace = { tabs: [], activeTab: null, isolated: [], profiles: [], activeProfile: "", panes: [], weights: {} };

/** Sessions are shown instead of the tab page. */
export const inSessions = (s: { ws: Workspace }) => s.ws.panes.length > 0;

/** Shown only for the instant before the workspace has been read. */
function placeholderTab(): Tab {
  return { id: "boot", kind: "newtab", url: "", title: "New Tab", loading: false, canBack: false, canFwd: false };
}

/* Address and title changes reach the workspace a moment later, in one `tab_update`, not on every event. */
const syncTimers = new Map<string, ReturnType<typeof setTimeout>>();
function flushTabSync(id: string) {
  clearTimeout(syncTimers.get(id));
  syncTimers.delete(id);
  const t = useApp.getState().tabs.find((x) => x.id === id);
  if (!t) return;
  void call("tab_update", { id, url: wsUrlFor(t.kind, t.url), title: t.title }).catch(() => {});
}
function scheduleTabSync(id: string) {
  clearTimeout(syncTimers.get(id));
  syncTimers.set(id, setTimeout(() => flushTabSync(id), 600));
}
export function flushAllTabSyncs() {
  for (const id of [...syncTimers.keys()]) flushTabSync(id);
}

/** Typed something that is neither an address nor a search. */
function nowhere(input: string) {
  if (input.trim()) toast("Threadix opens web pages, not files or scripts from this computer. It was not sent anywhere.");
}

interface Omnibox {
  focused: boolean;
  value: string;
  /** user typed since focus (suggestions appear only then) */
  dirty: boolean;
  sel: number;
}

export interface PaneLive {
  url?: string;
  title?: string;
}

export interface AppState extends Persisted {
  ready: boolean;
  /** the workspace as the backend last confirmed it (tabs, sessions, open panes, weights) */
  ws: Workspace;
  /** what the open panes' pages last reported (address, title); not stored */
  paneLive: Record<string, PaneLive>;
  /** broadcast prompt: the text, and open panes switched off for it */
  broadcast: { draft: string; off: string[] };
  /** bumps when the broadcast prompt should take keyboard focus */
  promptNonce: number;
  omni: Omnibox;
  /** typed in the address bar and not yet used, by tab: it stays while you look at the page or another tab */
  drafts: Record<string, string>;
  omniNonce: number;
  /** bumps when a native page view should grab keyboard focus */
  pageFocusNonce: number;
  blockers: string[];
  online: boolean; // main window focused
  mockOverlay: { view: string; x: number; y: number; w: number; h: number; payload?: unknown } | null;

  init(p: Partial<Persisted> | null, w: Workspace): void;
  applyWorkspace(w: Workspace): void;
  activeTab(): Tab;
  /** M3 startup choice "new tab": one blank tab, the sessions and panes stay */
  startFresh(): Promise<void>;

  /** `after`: the tab it belongs next to. `at`: an exact place. */
  newTab(o?: { kind?: TabKind; url?: string; background?: boolean; focusOmni?: boolean; title?: string; after?: string; at?: number; pinned?: boolean; private?: boolean }): Promise<string>;
  activate(id: string): void;
  /** False if it is still open. */
  closeTab(id: string): Promise<boolean>;
  /** The last one closed, or the one named. */
  reopenClosed(which?: ClosedTab, background?: boolean): Promise<void>;
  /** live reorder while dragging; `commitTabMove` sends it */
  moveTab(id: string, toIndex: number): void;
  commitTabMove(id: string, from: number): Promise<void>;
  cycle(delta: number): void;
  selectNth(n: number): void;
  patchTab(id: string, patch: Partial<Tab>): void;

  /** open this tab's address in place */
  navigate(tabId: string, input: string): void;
  /** address bar: opens a new tab (a blank New Tab page is filled instead); `here` navigates the current tab */
  openAddress(input: string, here?: boolean): void;
  go(url: string, here?: boolean): void;
  openUrl(url: string, o?: { newTab?: boolean; background?: boolean }): void;
  openInternal(kind: Exclude<TabKind, "web" | "newtab">, section?: string): void;
  goHistory(delta: -1 | 1): void;
  reload(): void;

  openWorkstation(providerIds?: string[]): Promise<void>;
  patchPane(id: string, patch: PaneLive): void;
  setDraft(draft: string): void;
  toggleBroadcastTarget(id: string): void;

  toggleBookmark(url?: string, title?: string): void;
  removeBookmark(id: string): void;
  /** False if the address is not one. */
  editBookmark(id: string, change: { title?: string; url?: string; folder?: string }): boolean;
  renameFolder(from: string, to: string): void;
  removeFolder(name: string): void;
  openFolder(name: string): Promise<void>;
  /** Removes pages from history, with an Undo. */
  forgetPages(match: (h: HistoryEntry) => boolean, what?: string): void;
  clearHistory(range: Range): void;
  addShortcut(title: string, url: string): void;
  removeShortcut(id: string): void;

  recordVisit(url: string, title: string): void;
  notify(n: Omit<Notice, "id" | "ts">): void;
  dismissNotice(id: string): void;
  addUsage(seconds: number, trackers: number): void;

  setOmni(p: Partial<Omnibox>): void;
  /** No text forgets it. */
  setTyped(id: string, text?: string): void;
  focusOmnibox(): void;
  setBlocker(key: string, on: boolean): void;
}

export const useApp = create<AppState>((set, get) => ({
  tabs: [placeholderTab()],
  activeId: "boot",
  closed: [],
  bookmarks: DEFAULT_BOOKMARKS,
  history: [],
  notices: [],
  usage: {},
  shortcuts: DEFAULT_SHORTCUTS,
  legacyImported: false,
  ready: false,
  ws: EMPTY_WS,
  paneLive: {},
  broadcast: { draft: "", off: [] },
  promptNonce: 0,
  omni: { focused: false, value: "", dirty: false, sel: 0 },
  drafts: {},
  omniNonce: 0,
  pageFocusNonce: 0,
  blockers: [],
  online: true,
  mockOverlay: null,

  init(p, w) {
    const base = p ?? {};
    // one damaged part must not take the rest down with it
    const list = <T,>(x: T[] | undefined, none: T[]) => (Array.isArray(x) ? x.filter((i) => i && typeof i === "object") : none);
    set({
      closed: list(base.closed, []),
      bookmarks: list(base.bookmarks, DEFAULT_BOOKMARKS),
      history: list(base.history, []),
      notices: list(base.notices, []),
      usage: base.usage ?? {},
      shortcuts: list(base.shortcuts, DEFAULT_SHORTCUTS),
      legacyImported: !!base.legacyImported,
      ready: true,
    });
    get().applyWorkspace(w);
    // Tabs are rebuilt from the workspace, which doesn't store pins or mutes: put them back.
    const saved = new Map(list(base.tabs, []).map((t) => [t.id, t]));
    set((s) => ({ tabs: s.tabs.map((t) => ({ ...t, pinned: saved.get(t.id)?.pinned, muted: saved.get(t.id)?.muted })) }));
  },

  applyWorkspace(w) {
    set((s) => {
      const merged = mergeTabs(s.tabs.filter((t) => t.id !== "boot"), w);
      const same = merged.length === s.tabs.length && merged.every((t, i) => t === s.tabs[i]);
      const tabs = same ? s.tabs : merged;
      const off = s.broadcast.off.filter((id) => w.isolated.some((x) => x.id === id));
      return {
        ws: w,
        tabs,
        activeId: activeIdOf(w, tabs),
        broadcast: off.length === s.broadcast.off.length ? s.broadcast : { ...s.broadcast, off },
      };
    });
  },

  activeTab() {
    const s = get();
    return s.tabs.find((t) => t.id === s.activeId) ?? s.tabs[0];
  },

  async startFresh() {
    const old = get().ws.tabs.map((t) => t.id);
    const id = await get().newTab();
    if (!id) return;
    for (const o of old) await tryWs("tab_close", { id: o });
  },

  newTab(o = {}) {
    // One at a time, in the order asked: two at once each looked for "the tab that is new" in the same list.
    return inTurn(async () => {
      const kind = o.kind ?? (o.url ? "web" : "newtab");
      const input = o.url ?? (kind === "web" || kind === "newtab" ? "" : wsUrlFor(kind, ""));
      const before = new Set(get().ws.tabs.map((t) => t.id));
      const w = await tryWs("tab_open", { input, activate: !o.background, private: o.private });
      if (!w) return "";
      const fresh = w.tabs.filter((t) => !before.has(t.id));
      const id = fresh[fresh.length - 1]?.id ?? "";
      if (!id) return "";
      const opener = o.after ? w.tabs.findIndex((t) => t.id === o.after) : -1;
      const wanted = o.at ?? (opener < 0 ? undefined : opener + 1);
      if (o.pinned) get().patchTab(id, { pinned: true });
      if (wanted !== undefined) {
        const to = clampToPins(get().tabs, id, wanted);
        if (to < w.tabs.length - 1) await tryWs("tab_move", { id, to });
      }
      if (o.title) get().patchTab(id, { title: o.title });
      if (!o.background) {
        if (kind === "newtab" || o.focusOmni) get().focusOmnibox();
        else set((s) => ({ pageFocusNonce: s.pageFocusNonce + 1 }));
      }
      return id;
    });
  },

  activate(id) {
    // clicking the current tab while sessions are shown goes back to it
    if ((get().activeId === id && !inSessions(get())) || !get().tabs.some((t) => t.id === id)) return;
    set((s) => ({ ws: { ...s.ws, panes: [] }, activeId: id, pageFocusNonce: s.pageFocusNonce + 1, omni: { ...s.omni, focused: false, dirty: false } }));
    if (get().tabs.find((t) => t.id === id)?.kind === "newtab") get().focusOmnibox();
    void tryWs("tab_activate", { id });
  },

  async closeTab(id) {
    const tab = get().tabs.find((t) => t.id === id);
    if (!tab || !(await confirmClose(id))) return false;
    const at = get().tabs.findIndex((t) => t.id === id);
    if (at < 0) return false; // closed some other way while you were being asked
    clearTimeout(syncTimers.get(id));
    syncTimers.delete(id);
    const here = get().activeId;
    // The page's native view is closed by the view manager once the tab has left the workspace.
    const w = await tryWs("tab_close", { id });
    if (!w) return false;
    get().setTyped(id);
    // only now: a tab that could not be closed is not a closed tab
    if (tab.kind !== "newtab" && !isPrivate(id)) {
      const gone: ClosedTab = { kind: tab.kind, url: tab.url, title: tab.title, at, pinned: tab.pinned };
      set((s) => ({ closed: [gone, ...s.closed].slice(0, MAX_CLOSED) }));
    }
    if (inSessions(get())) return true;
    // the address bar belonged to the closed tab: let it show the one you are on now
    const moved = get().activeId !== here;
    set((s) => ({ pageFocusNonce: s.pageFocusNonce + 1, ...(moved ? { omni: { ...s.omni, focused: false, dirty: false } } : {}) }));
    if (get().activeTab().kind === "newtab") get().focusOmnibox();
    return true;
  },

  async reopenClosed(which, background) {
    const back = which ?? get().closed[0];
    if (!back || !get().closed.includes(back)) return;
    set((s) => ({ closed: s.closed.filter((x) => x !== back) })); // now, so a quick second press takes the next one
    if (back.kind !== "web" && get().tabs.some((t) => t.kind === back.kind)) {
      if (!background) get().openInternal(back.kind as InternalKind); // Settings and the like are open once
      return;
    }
    const id = await get().newTab({ kind: back.kind, url: back.url || undefined, title: back.title, at: back.at, pinned: back.pinned, background });
    if (!id) set((s) => ({ closed: [back, ...s.closed].slice(0, MAX_CLOSED) }));
  },

  moveTab(id, toIndex) {
    set((s) => {
      const tabs = moveItem(s.tabs, id, clampToPins(s.tabs, id, toIndex));
      return tabs.every((t, i) => t === s.tabs[i]) ? s : { tabs };
    });
  },

  async commitTabMove(id, from) {
    const to = get().tabs.findIndex((t) => t.id === id);
    if (to < 0 || to === from) return;
    await tryWs("tab_move", { id, to });
  },

  cycle(delta) {
    const { tabs, activeId } = get();
    // from the sessions, the first press returns to the tab you were on
    if (inSessions(get())) return get().activate(activeId);
    const i = tabs.findIndex((t) => t.id === activeId);
    get().activate(tabs[(i + delta + tabs.length) % tabs.length].id);
  },

  selectNth(n) {
    const { tabs } = get();
    get().activate((n >= 9 ? tabs[tabs.length - 1] : tabs[n - 1] ?? tabs[tabs.length - 1]).id);
  },

  patchTab(id, patch) {
    const s = get();
    // As in Chrome: a new address replaces what was typed, except while you are typing it.
    if (patch.url !== undefined && s.drafts[id] && !(s.omni.focused && s.activeId === id) && s.tabs.find((t) => t.id === id)?.url !== patch.url) s.setTyped(id);
    set((s) => ({ tabs: s.tabs.map((t) => (t.id === id ? { ...t, ...patch } : t)) }));
    if ("url" in patch || "title" in patch || "kind" in patch) scheduleTabSync(id);
  },

  navigate(tabId, input) {
    const s = get();
    const tab = s.tabs.find((t) => t.id === tabId);
    if (!tab) return;
    const r = resolveInput(input, getSettings().searchEngine);
    if (!r) return nowhere(input);
    get().activate(tabId);
    get().setTyped(tabId);
    set((st) => ({ omni: { ...st.omni, focused: false, dirty: false, value: "" } }));
    if (r.type === "internal") {
      if (r.kind === "workstation") void get().openWorkstation();
      else if (r.kind === "newtab") get().patchTab(tabId, { kind: "newtab", url: "", title: "New Tab", loading: false });
      else get().openInternal(r.kind as "settings" | "downloads" | "history" | "extensions" | "overview");
      return;
    }
    const url = r.url;
    if (tab.kind === "web" && hasView(tabLabel(tab.id))) {
      get().patchTab(tabId, { url, loading: true, title: titleFromUrl(url) });
      void navigateView(tabLabel(tab.id), url, tab.loading);
    } else {
      // newtab / settings / downloads / not-yet-created web tab becomes a web tab in place
      get().patchTab(tabId, { kind: "web", url, loading: true, title: titleFromUrl(url), favicon: undefined, canBack: false, canFwd: false });
    }
    set((st) => ({ pageFocusNonce: st.pageFocusNonce + 1 }));
    // A navigation that never produces a page-load event (blocked, invalid, offline) must not spin forever.
    setTimeout(() => {
      if (get().tabs.find((t) => t.id === tabId)?.loading) get().patchTab(tabId, { loading: false });
    }, 45_000);
  },

  go(url, here = false) {
    if (!isWebUrl(url)) return;
    const active = get().activeTab();
    if (here || isBlankNewTab(active)) get().navigate(active.id, url);
    else void get().newTab({ url, private: isPrivate(active.id) }); // a private tab only leads to private tabs
  },

  openAddress(input, here = false) {
    const r = resolveInput(input, getSettings().searchEngine);
    if (!r) return nowhere(input);
    set((st) => ({ omni: { ...st.omni, focused: false, dirty: false, value: "" } }));
    if (r.type === "internal") {
      if (r.kind === "workstation") void get().openWorkstation();
      else if (r.kind === "newtab") void get().newTab();
      else get().openInternal(r.kind as "settings" | "downloads" | "history" | "extensions" | "overview");
      return;
    }
    get().go(r.url, here);
  },

  openUrl(url, o = {}) {
    if (!isWebUrl(url)) return;
    if (o.newTab) void get().newTab({ url, background: o.background });
    else get().navigate(get().activeTab().id, url);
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
    if (isBlankNewTab(active)) {
      get().activate(active.id);
      get().patchTab(active.id, { kind, url: "", title: defaultTitleFor(kind, ""), section });
      return;
    }
    void get().newTab({ kind }).then((id) => id && section && get().patchTab(id, { section }));
  },

  goHistory(delta) {
    const tab = get().activeTab();
    if (!inSessions(get()) && tab.kind === "web") void call("view_history", { label: tabLabel(tab.id), delta });
  },

  reload() {
    const tab = get().activeTab();
    if (inSessions(get()) || tab.kind !== "web") return;
    if (tab.loading) void call("view_stop", { label: tabLabel(tab.id) });
    else void call("view_reload", { label: tabLabel(tab.id) });
  },

  openWorkstation: (providerIds) => sessions.openWorkstation(providerIds),

  patchPane(id, patch) {
    set((s) => ({ paneLive: { ...s.paneLive, [id]: { ...s.paneLive[id], ...patch } } }));
  },

  setDraft(draft) {
    set((s) => ({ broadcast: { ...s.broadcast, draft } }));
  },

  toggleBroadcastTarget(id) {
    set((s) => {
      const off = s.broadcast.off.includes(id) ? s.broadcast.off.filter((x) => x !== id) : [...s.broadcast.off, id];
      return { broadcast: { ...s.broadcast, off } };
    });
  },

  toggleBookmark(url, title) {
    const tab = get().activeTab();
    const u = url ?? (tab.kind === "web" && !inSessions(get()) ? tab.url : "");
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
    const at = get().bookmarks.findIndex((b) => b.id === id);
    const gone = get().bookmarks[at];
    if (gone) {
      toast("Bookmark removed", 6000, () => {
        dismissToast();
        set((s) => (s.bookmarks.some((b) => b.id === id) ? s : { bookmarks: [...s.bookmarks.slice(0, at), gone, ...s.bookmarks.slice(at)] }));
      });
    }
    set((s) => ({ bookmarks: s.bookmarks.filter((b) => b.id !== id) }));
  },

  editBookmark(id, change) {
    const r = change.url === undefined ? null : resolveInput(change.url, "duckduckgo");
    if (change.url !== undefined && (r?.type !== "url" || !isWebUrl(r.url))) return false;
    set((s) => ({
      bookmarks: s.bookmarks.map((b) => {
        if (b.id !== id) return b;
        const url = r?.type === "url" ? r.url : b.url;
        const moved = hostOf(url) !== hostOf(b.url); // another site: its old icon and colour are wrong
        const folder = change.folder === undefined ? b.folder : change.folder.trim() || undefined;
        return { ...b, url, title: change.title?.trim().slice(0, 200) || b.title, folder, ...(moved ? { icon: undefined, color: undefined } : {}) };
      }),
    }));
    return true;
  },

  renameFolder(from, to) {
    const name = to.trim().slice(0, 100);
    if (name && name !== from) set((s) => ({ bookmarks: s.bookmarks.map((b) => (b.folder === from ? { ...b, folder: name } : b)) }));
  },

  removeFolder(name) {
    const before = get().bookmarks;
    const gone = before.filter((b) => b.folder === name);
    if (!gone.length) return;
    set({ bookmarks: before.filter((b) => b.folder !== name) });
    toast(`Folder removed, with ${gone.length} bookmark${gone.length === 1 ? "" : "s"}`, 8000, () => {
      dismissToast();
      set((s) => ({ bookmarks: [...s.bookmarks, ...gone.filter((g) => !s.bookmarks.some((b) => b.id === g.id))] }));
    });
  },

  async openFolder(name) {
    const all = get().bookmarks.filter((b) => b.folder === name);
    const some = all.slice(0, MAX_AT_ONCE);
    for (const b of some) if (!(await get().newTab({ url: b.url, title: b.title, background: true }))) return;
    if (all.length > some.length) toast(`Opened the first ${some.length} of ${all.length}`);
  },

  forgetPages(match, what) {
    const gone = get().history.filter(match);
    if (!gone.length) return;
    const out = new Set(gone);
    set((s) => ({ history: s.history.filter((h) => !out.has(h)) }));
    toast(what ?? `Removed ${gone.length} page${gone.length === 1 ? "" : "s"} from history`, 8000, () => {
      dismissToast();
      set((s) => ({ history: putBack(s.history, gone, MAX_HISTORY) }));
    });
  },

  clearHistory(range) {
    const from = since(range);
    if (range !== "all") return get().forgetPages((h) => h.ts >= from);
    const { history, closed } = get();
    set({ history: [], closed: [] }); // the list of closed tabs is history too
    toast("History cleared", 8000, () => {
      dismissToast();
      set((s) => ({ history: putBack(s.history, history, MAX_HISTORY), closed: [...s.closed, ...closed].slice(0, MAX_CLOSED) }));
    });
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
    if (!isWebUrl(url) || url.length > MAX_VISIT_URL || !getSettings().recordHistory) return;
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

  setTyped(id, text) {
    set((s) => {
      if ((s.drafts[id] ?? "") === (text ?? "")) return s;
      const { [id]: _, ...rest } = s.drafts;
      return { drafts: text ? { ...rest, [id]: text } : rest };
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
    tabs: s.tabs.filter((t) => !isPrivate(t.id)).map((t) => ({ ...t, loading: false })),
    activeId: s.activeId,
    closed: s.closed,
    bookmarks: s.bookmarks,
    history: s.history,
    notices: s.notices,
    usage: s.usage,
    shortcuts: s.shortcuts,
    legacyImported: s.legacyImported,
  };
}

/** Debounced write of durable state into the Rust-owned data directory. */
export function startPersistence() {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let slow: ReturnType<typeof setTimeout> | undefined;
  let last = "";
  let failures = 0;
  const parts = (s: AppState) => [s.usage, s.tabs, s.activeId, s.closed, s.bookmarks, s.history, s.notices, s.shortcuts, s.legacyImported];
  let seen: unknown[] = [];
  const flush = () => {
    clearTimeout(slow);
    timer = slow = undefined;
    const json = savedText(selectPersisted(useApp.getState()));
    if (json === last) return;
    last = json;
    call("kv_set", { key: "app", value: json }).then(
      () => {
        if (failures) useProblems.setState({ saveFailed: false });
        failures = 0;
      },
      (e) => {
        if (messageOf(e) !== "locked") useProblems.setState({ saveFailed: true });
        // locked, or the drive is away: nothing was kept, so it is not "already saved"
        if (last === json) last = "";
        timer ??= setTimeout(flush, Math.min(60_000, 2000 * 2 ** failures++));
      },
    );
  };
  useApp.subscribe((s) => {
    if (!s.ready) return;
    // most changes (typing, focus, a spinner) are not saved: do not write everything out to find that out
    const now = parts(s);
    if (now.every((x, i) => x === seen[i])) return;
    const onlyCounters = now.every((x, i) => i === 0 || x === seen[i]);
    seen = now;
    if (onlyCounters) return void (slow ??= setTimeout(flush, COUNTERS_EVERY));
    timer ??= setTimeout(flush, 600); // not pushed back by later changes, so a busy page cannot put it off for ever
  });
  window.addEventListener("beforeunload", () => {
    flushAllTabSyncs();
    flush();
    flushHome();
  });
}

export { INTERNAL, runWs };

useLock.subscribe((s) => {
  if (s.status?.unlocked === false) useApp.setState({ drafts: {} });
});
