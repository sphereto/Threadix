/**
 * Native view manager.
 *
 * Every web tab and every AI pane is a native child webview. The React UI renders an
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
import { call, on } from "../lib/tauri";
import { runCommand } from "./commands";
import { useApp } from "./app-ref";
import type { Tab } from "../types";

export const tabLabel = (id: string) => `tab-${id}`;
export const paneLabel = (tabId: string, paneId: string) => `pane-${tabId}-${paneId}`;

const slots = new Map<string, HTMLElement>();
const created = new Set<string>();
const creating = new Set<string>();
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
    if (slots.get(label) === el) slots.delete(label);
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

/** label → URL for every view that should currently exist */
function wantedViews(tabs: Tab[]): Map<string, string> {
  const m = new Map<string, string>();
  for (const t of tabs) {
    if (t.kind === "web") m.set(tabLabel(t.id), t.url);
    else if (t.kind === "workstation") for (const p of t.ws?.panes ?? []) m.set(paneLabel(t.id, p.id), p.url);
  }
  return m;
}

async function createView(label: string, url: string, x: number, y: number, w: number, h: number) {
  creating.add(label);
  try {
    await call("view_create", { args: { label, url, x, y, w, h, visible: true } });
    created.add(label);
    sent.set(label, `${x},${y},${w},${h}`);
  } catch (e) {
    console.error("view_create failed", label, e);
  } finally {
    creating.delete(label);
  }
  if (pendingFocus === label) {
    pendingFocus = null;
    void call("view_focus", { label });
  }
  schedule();
}

async function flush() {
  const app = useApp.getState();
  if (!app.ready) return;
  const blocked = app.blockers.length > 0;
  const wanted = wantedViews(app.tabs);
  const items: { label: string; x: number; y: number; w: number; h: number; visible: boolean }[] = [];

  for (const [label, el] of slots) {
    const url = wanted.get(label);
    if (url === undefined) continue;
    const r = el.getBoundingClientRect();
    const ok = !blocked && el.isConnected && r.width > 2 && r.height > 2;
    const x = Math.round(r.left), y = Math.round(r.top), w = Math.round(r.width), h = Math.round(r.height);
    if (!created.has(label)) {
      if (ok && !creating.has(label)) void createView(label, url, x, y, w, h);
      continue;
    }
    const key = ok ? `${x},${y},${w},${h}` : "hide";
    if (sent.get(label) !== key) {
      sent.set(label, key);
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
      sent.set(label, "hide");
      items.push({ label, x: 0, y: 0, w: 1, h: 1, visible: false });
    }
  }
  if (items.length) await call("view_layout", { items });

  if (app.pageFocusNonce !== lastFocusNonce) {
    lastFocusNonce = app.pageFocusNonce;
    const t = app.activeTab();
    if (t.kind === "web" && !blocked) {
      const label = tabLabel(t.id);
      if (created.has(label) && sent.get(label) !== "hide") void call("view_focus", { label });
      else pendingFocus = label;
    }
  }
}

export function navigateView(label: string, url: string) {
  if (created.has(label)) return call("view_navigate", { label, url });
}

export function closeViews(tab: Tab) {
  const drop = (l: string) => {
    created.delete(l);
    creating.delete(l);
    sent.delete(l);
  };
  if (tab.kind === "web") {
    drop(tabLabel(tab.id));
    void call("view_close", { label: tabLabel(tab.id) });
  } else if (tab.kind === "workstation") {
    for (const p of tab.ws?.panes ?? []) drop(paneLabel(tab.id, p.id));
    void call("view_close_prefix", { prefix: `pane-${tab.id}-` });
  }
}

/** Send JS to a pane's page (prompt broadcast). */
export function evalInView(label: string, js: string) {
  return created.has(label) ? call("view_eval", { label, js }) : Promise.resolve();
}

/* ───────────── events coming back from the Rust side ───────────── */

function parse(label: string): { tabId: string; paneId?: string } | null {
  const m = /^tab-([a-z0-9]+)$/.exec(label);
  if (m) return { tabId: m[1] };
  const p = /^pane-([a-z0-9]+)-([a-z0-9]+)$/.exec(label);
  return p ? { tabId: p[1], paneId: p[2] } : null;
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

  await on<{ label: string; url: string }>("view://navigated", ({ label, url }) => {
    const r = parse(label);
    if (!r) return;
    if (r.paneId) app().patchPane(r.tabId, r.paneId, { url });
    else app().patchTab(r.tabId, { url, loading: true });
  });

  await on<{ label: string; url: string; loading: boolean }>("view://load", ({ label, url, loading }) => {
    const r = parse(label);
    if (!r) return;
    if (r.paneId) return app().patchPane(r.tabId, r.paneId, { url });
    app().patchTab(r.tabId, loading ? { url, loading } : { url, loading, settledUrl: url });
    if (!loading) {
      const t = app().tabs.find((x) => x.id === r.tabId);
      if (t) app().recordVisit(url, t.title);
    }
  });

  await on<{ label: string; title: string }>("view://title", ({ label, title }) => {
    const r = parse(label);
    if (!r || !title) return;
    if (r.paneId) app().patchPane(r.tabId, r.paneId, { title });
    else {
      app().patchTab(r.tabId, { title });
      const t = app().tabs.find((x) => x.id === r.tabId);
      if (t) app().recordVisit(t.url, title);
    }
  });

  await on<{ label: string; url: string; title: string; favicon: string | null; canBack: boolean; canFwd: boolean; blocked: number }>(
    "view://report",
    (rep) => {
      const r = parse(rep.label);
      if (!r) return;
      if (rep.blocked) app().addUsage(0, rep.blocked);
      if (r.paneId) {
        app().patchPane(r.tabId, r.paneId, { url: rep.url || undefined, title: rep.title || undefined } as never);
        return;
      }
      const prev = app().tabs.find((x) => x.id === r.tabId);
      if (!prev) return;
      app().patchTab(r.tabId, {
        url: rep.url || prev.url,
        title: rep.title || prev.title,
        favicon: rep.favicon ?? prev.favicon,
        canBack: rep.canBack,
        canFwd: rep.canFwd,
        settledUrl: rep.url || prev.settledUrl,
      });
      if (rep.url && rep.url !== prev.url) app().recordVisit(rep.url, rep.title || prev.title);
    },
  );

  await on<{ label: string; url: string }>("view://new-window", ({ label, url }) => {
    const r = parse(label);
    const now = Date.now();
    // only the page you're looking at may open tabs, and not in a flood
    if (!r || r.tabId !== app().activeId || now - lastNewWindow < 500) return;
    lastNewWindow = now;
    app().newTab({ url });
  });

  await on<{ label: string; name: string; url?: string; background?: boolean }>("view://shortcut", ({ label, name, url, background }) => {
    const r = parse(label);
    if (!r || r.tabId !== app().activeId) return;
    if (name === "link.open") {
      const now = Date.now();
      if (!url || now - lastNewWindow < 250) return;
      lastNewWindow = now;
      app().newTab({ url, background: !!background });
      return;
    }
    runCommand(name);
  });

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
