import { toast } from "../features/panes/toast";
import { KEYS, shortcutFor } from "../lib/keys";
import { isPrivate } from "../lib/private";
import { uid } from "../lib/format";
import { answerDialog } from "./pagedialog";
import { pickPageMenu, type MenuRow } from "./pagemenu";
import { findStep, openFind } from "./find";
import { call } from "../lib/tauri";
import { useApp } from "./app-ref";
import { getSettings, patchSettings } from "./settings";
import { tabAction, zoomActive } from "./tabview";
import { tabLabel } from "./native";
import { IS_MAC } from "../lib/tauri";
import type { IconName } from "../components/Icon";
import { MOD, tokens } from "../lib/shortcut-text";
import { hostOf, isWebUrl } from "../lib/url";
import table from "../shortcuts.json" with { type: "json" };

/** Execute a named browser command — shared by keyboard, menus, overlay and web-page shortcuts. */
export function runCommand(name: string, arg?: unknown) {
  const s = useApp.getState();
  const tab = s.activeTab();
  // the tab page is hidden while sessions are shown: never act on it unseen
  if (s.ws.panes.length && typeof arg !== "string" && ["tab.close", "devtools", "print"].includes(name)) return;
  switch (name) {
    case "tab.new": return void s.newTab();
    case "tab.private": return void s.newTab({ private: true, focusOmni: true });
    case "tab.close": return void s.closeTab(typeof arg === "string" ? arg : s.activeId); // the menu names the tab
    case "tab.next": return s.cycle(1);
    case "tab.prev": return s.cycle(-1);
    case "tab.move.next": return moveActiveTab(1);
    case "tab.move.prev": return moveActiveTab(-1);
    case "tab.reopen": return void s.reopenClosed();
    case "omnibox.focus": return s.focusOmnibox();
    case "nav.reload": return s.reload();
    case "nav.stop": return void (tab.kind === "web" && tab.loading && !s.ws.panes.length && call("view_stop", { label: tabLabel(tab.id) }));
    case "nav.home": return goHome();
    case "nav.back": return s.goHistory(-1);
    case "nav.forward": return s.goHistory(1);
    case "bookmark.toggle": return s.toggleBookmark();
    case "page.settings": return s.openInternal("settings", typeof arg === "string" ? arg : undefined);
    case "page.downloads": return s.openInternal("downloads");
    case "page.history": return s.openInternal("history");
    case "page.extensions": return s.openInternal("extensions");
    case "page.overview": return s.openInternal("overview");
    case "page.bookmarks": return s.openInternal("settings", "bookmarks");
    case "page.cleardata": return s.openInternal("settings", "sitedata");
    case "bookmark.all": return bookmarkAllTabs();
    case "page.fullscreen": return void toggleFullscreen();
    case "bookmarks.toggle": return void patchSettings({ bookmarksBar: !getSettings().bookmarksBar });
    case "zoom.in": return zoomActive(1);
    case "zoom.out": return zoomActive(-1);
    case "zoom.reset": return zoomActive(0);
    case "tab.newRight": case "tab.reload": case "tab.duplicate": case "tab.mute": case "tab.pin": case "tab.closeOthers": case "tab.closeRight": case "tab.closeLeft": case "tab.copy":
      return void tabAction(name, String(arg));
    case "page.find": return void (tab.kind === "web" && openFind(tabLabel(tab.id)));
    case "find.next": return void (tab.kind === "web" && !s.ws.panes.length && findStep(1, tabLabel(tab.id)));
    case "find.prev": return void (tab.kind === "web" && !s.ws.panes.length && findStep(-1, tabLabel(tab.id)));
    case "ctx.pick": return void pickPageMenu(arg as MenuRow["pick"]);
    case "dialog.answer": return answerDialog(arg as Parameters<typeof answerDialog>[0]);
    case "ws.open": return void s.openWorkstation();
    case "devtools": return void (tab.kind === "web" && call("view_devtools", { label: tabLabel(tab.id) }));
    case "print": return void (tab.kind === "web" && call("view_print", { label: tabLabel(tab.id) }));
    case "quit": return void call("app_quit");
    case "open-url": return typeof arg === "string" ? s.openUrl(arg, { newTab: true }) : undefined;
    default:
      if (name.startsWith("tab.select.")) s.selectNth(Number(name.slice(11)));
  }
}

/** Move the tab you are on one place along the strip, as Ctrl+Shift+PgUp/PgDn do in Chrome. */
function moveActiveTab(delta: 1 | -1) {
  const s = useApp.getState();
  if (s.ws.panes.length) return;
  const from = s.tabs.findIndex((t) => t.id === s.activeId);
  const to = from + delta;
  if (from < 0 || to < 0 || to >= s.tabs.length) return;
  s.moveTab(s.activeId, to);
  void s.commitTabMove(s.activeId, from);
}

/** Alt+Home: the start page you set, or the New Tab page. */
function goHome() {
  const s = useApp.getState();
  const home = getSettings().startUrl.trim();
  if (s.ws.panes.length) return;
  if (home && getSettings().startup === "page") s.openAddress(home, true);
  else void s.newTab(); // no start page: the New Tab page is home
}

/** Ctrl+Shift+D: every open page that is not private and not yet bookmarked goes into a new folder. */
function bookmarkAllTabs() {
  const s = useApp.getState();
  const have = new Set(s.bookmarks.map((b) => b.url.replace(/\/$/, "")));
  const folder = `Open tabs ${new Date().toLocaleDateString()}`;
  const add = s.tabs.filter((t) => t.kind === "web" && isWebUrl(t.url) && !isPrivate(t.id) && !have.has(t.url.replace(/\/$/, "")));
  if (!add.length) return toast("Every open page is bookmarked already");
  toast(`${add.length} page${add.length === 1 ? "" : "s"} added to “${folder}”`);
  useApp.setState((st) => ({
    bookmarks: [...st.bookmarks, ...add.map((t) => ({ id: uid(6), title: (t.title || hostOf(t.url)).slice(0, 200), url: t.url, folder }))],
  }));
}

/** F11: the whole window, as in Chrome. */
async function toggleFullscreen() {
  try {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    const win = getCurrentWindow();
    await win.setFullscreen(!(await win.isFullscreen()));
  } catch {
    /* not inside the app (browser preview) */
  }
}

/** Map a keydown to a command name (when the browser UI itself has focus). */
export function matchShortcut(e: KeyboardEvent): string | null {
  return shortcutFor(e, IS_MAC);
}

/** Settings → Shortcuts, built from the same table that decides what the keys do. */
const ICONS: Record<string, IconName> = {
  "tab.new": "plus", "tab.close": "close", "tab.reopen": "undo", "tab.next": "forward", "tab.prev": "back", "tab.select.1": "rows",
  "tab.move.next": "toRight", "tab.move.prev": "toLeft", "tab.private": "eyeOff", "omnibox.focus": "globe", "nav.back": "back",
  "nav.forward": "forward", "nav.home": "home", "nav.reload": "reload", "nav.stop": "close", "bookmark.toggle": "star", "bookmark.all": "star",
  "bookmarks.toggle": "star", "page.bookmarks": "folder", "page.history": "history", "page.downloads": "download", "page.cleardata": "trash",
  "page.find": "search", "find.next": "search", "find.prev": "search", "zoom.in": "plus", "zoom.out": "min", "zoom.reset": "restore",
  print: "print", "page.fullscreen": "expand", devtools: "code", "ws.open": "split", "page.settings": "gear",
};

export const SHORTCUT_LIST: { label: string; icon: IconName; combos: string[][] }[] = [
  ...table.rows.map((r: { label: string; cmd: string; show?: string[] }) => ({
    label: r.label,
    icon: ICONS[r.cmd] ?? "dots",
    combos: (r.show ?? Object.keys(KEYS).filter((k) => KEYS[k] === r.cmd && !(r.cmd === "zoom.in"))).map(tokens),
  })),
  { label: "Send prompt to all open panes", icon: "arrowUp", combos: [[MOD, "↵"]] },
];
export const MOD_LABEL = MOD;

/**
 * Re-trigger a download. Webviews have no "resume", so we visit the URL again in a
 * background tab (which starts the download) and close that tab once it has fired.
 */
export function retryDownload(url: string) {
  // made by a page out of its own memory: there is nothing to ask for again
  if (!isWebUrl(url)) return toast("This file was made by the page. Download it from there again.");
  void useApp.getState().newTab({ url, background: true }).then((id) => {
    if (!id) return;
    setTimeout(() => {
      const t = useApp.getState().tabs.find((x) => x.id === id);
      if (t && t.url === url) void useApp.getState().closeTab(id);
    }, 12_000);
  });
}
