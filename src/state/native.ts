/**
 * Native view manager.
 *
 * Every web tab and every isolated session is a native child webview. The React UI renders an
 * empty <NativeSlot/> where the page should appear; this module measures those slots
 * and tells Rust where to put the matching webview — all changes for a frame are
 * batched into ONE `view_layout` call, only when something actually moved.
 *
 * Rules enforced here:
 *  • views are created lazily (a restored background tab costs nothing until opened)
 *  • views are hidden, not destroyed, when you switch tabs (instant switching, state kept)
 *  • while a DOM overlay (omnibox suggestions, modal) is open, every native view is
 *    hidden — native views always paint above DOM, so this is the only way to show it.
 */
import { record, timed } from "../lib/timing";
import { findReport, openFind } from "./find";
import { isHandover } from "./handover";
import { clearLoadError, showLoadError } from "./loaderror";
import { showPageDialog, type PageDialog } from "./pagedialog";
import { showPageMenu, type PageMenu } from "./pagemenu";
import { isPrivate } from "../lib/private";
import { captureActive } from "./thumbs";
import { hostOf } from "../lib/url";
import { applyTabView } from "./tabview";
import { getSettings, patchSettings } from "./settings";
import { call, on } from "../lib/tauri";
import { toast } from "../features/panes/toast";
import { useProblems } from "../features/status/problems";
import { runCommand } from "./commands";
import { togglePane } from "./sessions";
import { useApp } from "./app-ref";
import { useLock } from "../features/lock";
import type { Isolated, Workspace } from "../lib/ws-types";
import type { Tab } from "../types";

/** Labels from docs/plan/CONTRACT.md: `tab-<id>` for shared tabs, `pane-iso-<id>` for isolated sessions. */
export const tabLabel = (id: string) => `tab-${id}`;
export const paneLabel = (id: string) => `pane-iso-${id}`;

const slots = new Map<string, HTMLElement>();
const created = new Set<string>();
const creating = new Set<string>();
/** Slots whose page was refused. Not retried until the slot is opened again. */
const failed = new Set<string>();
const sent = new Map<string, string>();
let raf = 0;
let lastFocusNonce = -1;
let pendingFocus: string | null = null;

export const hasView = (label: string) => created.has(label) || creating.has(label);

const ro = typeof ResizeObserver !== "undefined" ? new ResizeObserver(() => schedule()) : null;

export function registerSlot(label: string, el: HTMLElement): () => void {
  slots.set(label, el);
  ro?.observe(el);
  schedule();
  return () => {
    if (slots.get(label) === el) {
      slots.delete(label);
      failed.delete(label);
    }
    ro?.unobserve(el);
    schedule();
  };
}

export function schedule() {
  if (raf) return;
  raf = requestAnimationFrame(() => {
    raf = 0;
    void flush();
  });
}

interface Wanted {
  url: string;
  /** which cookie jar the page uses (CONTRACT.md, Views) */
  profile: string;
}

/**
 * label → what every view that should exist is. Every session is listed, open or not: a closed pane's page
 * stays loaded (hidden), and a session that has been removed is dropped here, which closes its page.
 */
function wantedViews(tabs: Tab[], isolated: Isolated[]): Map<string, Wanted> {
  const m = new Map<string, Wanted>();
  for (const t of tabs) if (t.kind === "web") m.set(tabLabel(t.id), { url: t.url, profile: "shared" });
  for (const s of isolated) m.set(paneLabel(s.id), { url: s.url, profile: `isolated:${s.id}` });
  return m;
}

const createdAt = new Map<string, number>(); // when each page view was asked for, to time its first load

async function createView(label: string, want: Wanted, x: number, y: number, w: number, h: number) {
  creating.add(label);
  try {
    createdAt.set(label, performance.now());
    await timed("Page view created", () => call("view_create", { args: { label, url: want.url, x, y, w, h, visible: true, profile: want.profile } }));
    created.add(label);
    sent.set(label, `${x},${y},${w},${h}`);
  } catch (e) {
    console.error("view_create failed", label, e);
    // A lock that lands mid-way is expected; the page is created after the unlock.
    if (String(e) !== "locked") {
      failed.add(label);
      toast(e);
    }
  } finally {
    creating.delete(label);
  }
  if (pendingFocus === label) {
    pendingFocus = null;
    void call("view_focus", { label });
  }
  schedule();
}

let flushing = false;
let flushAgain = false;

/** One layout pass at a time; a request that arrives during a pass runs right after it. */
async function flush() {
  if (flushing) {
    flushAgain = true;
    return;
  }
  flushing = true;
  try {
    await flushOnce();
  } finally {
    flushing = false;
    if (flushAgain) {
      flushAgain = false;
      schedule();
    }
  }
}

async function flushOnce() {
  const app = useApp.getState();
  // While locked the backend refuses view commands; the 500 ms timer catches up after unlock.
  if (!app.ready || useLock.getState().status?.unlocked === false) return;
  const blocked = app.blockers.length > 0;
  const wanted = wantedViews(app.tabs, app.ws.isolated);
  const items: { label: string; x: number; y: number; w: number; h: number; visible: boolean }[] = [];
  // What each item will have been told, recorded in `sent` only once view_layout succeeds. If the call fails
  // (the app is locked, the backend is busy) nothing is marked, so the next pass sends the same bounds again.
  const marks = new Map<string, string>();

  for (const [label, el] of slots) {
    const want = wanted.get(label);
    if (want === undefined) continue;
    const r = el.getBoundingClientRect();
    // A failed page is hidden so that its error panel, drawn by the interface, can be seen.
    const ok = !blocked && el.isConnected && r.width > 2 && r.height > 2 && !useProblems.getState().pages[label];
    const x = Math.round(r.left), y = Math.round(r.top), w = Math.round(r.width), h = Math.round(r.height);
    if (!created.has(label)) {
      if (ok && !creating.has(label) && !failed.has(label)) void createView(label, want, x, y, w, h);
      continue;
    }
    const key = ok ? `${x},${y},${w},${h}` : "hide";
    if (sent.get(label) !== key) {
      marks.set(label, key);
      items.push({ label, x, y, w, h, visible: ok });
    }
  }
  // Views with no on-screen slot (inactive tabs) are hidden; views nobody wants any more are closed.
  for (const label of [...created]) {
    if (!wanted.has(label)) {
      created.delete(label);
      sent.delete(label);
      void call("view_close", { label });
    } else if (!slots.has(label) && sent.get(label) !== "hide") {
      marks.set(label, "hide");
      items.push({ label, x: 0, y: 0, w: 1, h: 1, visible: false });
    }
  }
  if (items.length) {
    try {
      await timed("Pages laid out", () => call("view_layout", { items }));
      for (const [label, key] of marks) if (created.has(label)) sent.set(label, key);
    } catch (e) {
      console.warn("view_layout failed; it will be sent again", e);
    }
  }

  if (app.pageFocusNonce !== lastFocusNonce) {
    lastFocusNonce = app.pageFocusNonce;
    const t = app.activeTab();
    if (t.kind === "web" && !blocked && !app.ws.panes.length) {
      const label = tabLabel(t.id);
      if (created.has(label) && sent.get(label) !== "hide") void call("view_focus", { label });
      else pendingFocus = label;
    }
  }
}

export function navigateView(label: string, url: string) {
  if (created.has(label)) return call("view_navigate", { label, url });
}

/** Send JS to a pane's page (prompt broadcast). */
export function evalInView(label: string, js: string) {
  return created.has(label) ? call("view_eval", { label, js }) : Promise.resolve();
}

/* ───────────── events coming back from the Rust side ───────────── */

type Target = { kind: "tab" | "pane"; id: string };
function parse(label: string): Target | null {
  const p = /^pane-iso-([A-Za-z0-9]+)$/.exec(label);
  if (p) return { kind: "pane", id: p[1] };
  const t = /^tab-([A-Za-z0-9]+)$/.exec(label);
  return t ? { kind: "tab", id: t[1] } : null;
}

/** Ctrl+scroll zooms inside the engine: remember it for the site, as the keyboard zoom does. */
function rememberZoom(z: { label: string; factor: number; url: string }) {
  const tab = useApp.getState().tabs.find((t) => tabLabel(t.id) === z.label);
  if (!tab || isPrivate(tab.id) || !/^https?:/i.test(z.url)) return; // a saved zoom would name the site
  const host = hostOf(z.url);
  const zoom = { ...getSettings().zoom };
  const next = Math.round(z.factor * 100) / 100;
  if ((zoom[host] ?? 1) === next) return;
  if (next === 1) delete zoom[host];
  else zoom[host] = next;
  patchSettings({ zoom });
}

/** Keeps a bookmarked site's icon up to date, so bookmarks show it without the site being open. */
function rememberIcon(url: string, icon: string) {
  if (icon.length > 12_000) return;
  const site = hostOf(url);
  const stale = (b: { url: string; icon?: string }) => b.icon !== icon && hostOf(b.url) === site;
  if (useApp.getState().bookmarks.some(stale)) useApp.setState((s) => ({ bookmarks: s.bookmarks.map((b) => (stale(b) ? { ...b, icon } : b)) }));
}

let lastNewWindow = 0;
let wired = false;

export async function initNative() {
  if (wired) return;
  wired = true;
  window.addEventListener("resize", schedule);
  setInterval(schedule, 500); // cheap safety net for position-only layout shifts
  useApp.subscribe(schedule);

  const app = () => useApp.getState();

  // Backend-initiated workspace changes (a popup becoming a tab, a restore). Our own commands answer directly.
  await on<Workspace>("ws://changed", (w) => app().applyWorkspace(w));

  await on<{ label: string; url: string }>("view://navigated", ({ label, url }) => {
    const r = parse(label);
    if (!r) return;
    if (r.kind === "pane") app().patchPane(r.id, { url });
    else app().patchTab(r.id, { url, loading: true });
  });

  await on<{ label: string; url: string; loading: boolean }>("view://load", ({ label, url, loading }) => {
    if (loading) clearLoadError(label);
    else if (createdAt.has(label)) {
      record("First page load", performance.now() - createdAt.get(label)!);
      createdAt.delete(label);
    }
    const r = parse(label);
    if (!r) return;
    if (r.kind === "pane") return app().patchPane(r.id, { url });
    app().patchTab(r.id, loading ? { url, loading } : { url, loading, settledUrl: url });
    if (!loading) {
      applyTabView(r.id, url);
      const t = app().tabs.find((x) => x.id === r.id);
      if (t && !isPrivate(t.id)) app().recordVisit(url, t.title);
      // once it has drawn, keep a picture for the tab's hover card
      if (r.id === app().activeId) setTimeout(() => void captureActive(), 900);
    }
  });

  await on<{ label: string; title: string }>("view://title", ({ label, title }) => {
    const r = parse(label);
    if (!r || !title) return;
    if (r.kind === "pane") app().patchPane(r.id, { title });
    else {
      app().patchTab(r.id, { title });
      const t = app().tabs.find((x) => x.id === r.id);
      if (t && !isPrivate(t.id)) app().recordVisit(t.url, title);
    }
  });

  // Requests stopped at the network (T8): counted like the ones the page script stops.
  await on<{ label: string; count: number }>("view://blocked", ({ count }) => {
    if (count > 0) app().addUsage(0, count);
  });

  await on<{ label: string; url: string; title: string; favicon: string | null; canBack: boolean; canFwd: boolean; blocked: number }>(
    "view://report",
    (rep) => {
      const r = parse(rep.label);
      if (!r) return;
      if (rep.blocked) app().addUsage(0, rep.blocked);
      if (r.kind === "pane") {
        app().patchPane(r.id, { url: rep.url || undefined, title: rep.title || undefined });
        return;
      }
      const prev = app().tabs.find((x) => x.id === r.id);
      if (!prev) return;
      app().patchTab(r.id, {
        url: rep.url || prev.url,
        title: rep.title || prev.title,
        favicon: rep.favicon ?? prev.favicon,
        canBack: rep.canBack,
        canFwd: rep.canFwd,
        settledUrl: rep.url || prev.settledUrl,
      });
      if (rep.url && rep.url !== prev.url) app().recordVisit(rep.url, rep.title || prev.title);
      if (rep.favicon && !isPrivate(r.id)) rememberIcon(rep.url || prev.url, rep.favicon);
    },
  );

  // A page opening a window becomes a tab next to it. Only the page you are looking at may do that, and not in a flood.
  await on<Parameters<typeof showLoadError>[0]>("view://load-error", showLoadError);
  await on<Parameters<typeof findReport>[0]>("view://find", findReport);
  await on<{ label: string; factor: number; url: string }>("view://zoom", rememberZoom);
  await on<PageDialog>("view://page-dialog", (d) => void showPageDialog(d));
  await on<PageMenu>("view://context-menu", (m) => void showPageMenu(m));
  await on<{ label: string; url: string }>("view://new-window", ({ label, url }) => {
    const r = parse(label);
    const now = Date.now();
    if (!r || r.kind !== "tab" || r.id !== app().activeId || app().ws.panes.length || now - lastNewWindow < 500) return;
    lastNewWindow = now;
    void app().newTab({ private: isPrivate(r.id), url, after: r.id });
  });

  await on<{ label: string; name: string; url?: string; background?: boolean }>("view://shortcut", ({ label, name, url, background }) => {
    const r = parse(label);
    if (!r) return;
    // the visible page may send shortcuts: the active tab, or a pane that is open
    const panes = app().ws.panes;
    // A tab you have just left still holds the keyboard for a moment: what you press there is meant for what you see now.
    const justLeft = r.kind === "tab" && r.id !== app().activeId && isHandover(label);
    if (justLeft ? panes.length || name === "link.open" : r.kind === "tab" ? r.id !== app().activeId || panes.length : !panes.includes(r.id)) return;
    if (!justLeft && name === "page.find") return openFind(label);
    if (r.kind === "pane") {
      // these act on the pane they came from, not on the hidden tab
      if (name === "tab.close") return void togglePane(r.id);
      if (name === "nav.reload") return void call("view_reload", { label });
      if (name === "nav.back" || name === "nav.forward") return void call("view_history", { label, delta: name === "nav.back" ? -1 : 1 });
    }
    if (name === "link.open") {
      const now = Date.now();
      if (!url || now - lastNewWindow < 250) return;
      lastNewWindow = now;
      void app().newTab({ url, background: !!background, after: app().activeId });
      return;
    }
    runCommand(name);
  });

  // The backend closed a hidden page to free memory. Forgetting it here makes the next layout pass create it
  // again when it is shown; its back and forward history is gone.
  await on<{ label: string }>("view://unloaded", ({ label }) => {
    created.delete(label);
    sent.delete(label);
    const r = parse(label);
    if (r?.kind === "tab") app().patchTab(r.id, { canBack: false, canFwd: false, loading: false });
    schedule();
  });

  const problems = useProblems.getState();
  await on<{ label: string }>("view://crashed", ({ label }) => problems.setPage(label, "crashed"));
  await on<{ label: string }>("view://error", ({ label }) => problems.setPage(label, "stuck"));
  await on<{ ok: boolean }>("vault://status", ({ ok }) => useProblems.setState({ saveFailed: !ok }));
  await on("storage://lost", () => useProblems.setState({ lostOnLock: true }));
  await on<{ present: boolean }>("storage://drive", ({ present }) => useProblems.setState({ driveMissing: !present }));
  useProblems.subscribe(() => schedule());

  await on<boolean>("win://focus", (f) => useApp.setState({ online: f }));

  // A navigation that turns into a download never produces a page-load event. Without this the tab
  // would spin forever and the address bar would show the file URL instead of the page you're on.
  const seenDownloads = new Set<string>();
  await on<{ id: string; url: string; state: string }>("download://update", (d) => {
    if (d.state !== "progress" || seenDownloads.has(d.id)) return;
    seenDownloads.add(d.id);
    for (const t of app().tabs) {
      if (t.kind === "web" && t.loading && (t.url === d.url || t.id === app().activeId) && t.settledUrl) {
        app().patchTab(t.id, { url: t.settledUrl, loading: false });
      }
    }
  });
}

/** Where a page sits in the window, for menus that open at a point inside it. */
export function viewOrigin(label: string) {
  const [x = 0, y = 0] = (sent.get(label) ?? "").split(",").map(Number);
  return { x, y };
}
