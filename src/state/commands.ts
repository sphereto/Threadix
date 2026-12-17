import { answerDialog } from "./pagedialog";
import { pickPageMenu, type MenuRow } from "./pagemenu";
import { useFind } from "./find";
import { call } from "../lib/tauri";
import { useApp } from "./app-ref";
import { getSettings, patchSettings } from "./settings";
import { tabAction, zoomActive } from "./tabview";
import { tabLabel } from "./native";
import { IS_MAC } from "../lib/tauri";

/** Execute a named browser command — shared by keyboard, menus, overlay and web-page shortcuts. */
export function runCommand(name: string, arg?: unknown) {
  const s = useApp.getState();
  const tab = s.activeTab();
  // the tab page is hidden while sessions are shown: never act on it unseen
  if (s.ws.panes.length && ["tab.close", "devtools", "print"].includes(name)) return;
  switch (name) {
    case "tab.new": return void s.newTab();
    case "tab.private": return void s.newTab({ private: true, focusOmni: true });
    case "tab.close": return void s.closeTab(s.activeId);
    case "tab.next": return s.cycle(1);
    case "tab.prev": return s.cycle(-1);
    case "tab.reopen": return s.reopenClosed();
    case "omnibox.focus": return s.focusOmnibox();
    case "nav.reload": return s.reload();
    case "nav.back": return s.goHistory(-1);
    case "nav.forward": return s.goHistory(1);
    case "bookmark.toggle": return s.toggleBookmark();
    case "page.settings": return s.openInternal("settings", typeof arg === "string" ? arg : undefined);
    case "page.downloads": return s.openInternal("downloads");
    case "page.history": return s.openInternal("history");
    case "bookmarks.toggle": return void patchSettings({ bookmarksBar: !getSettings().bookmarksBar });
    case "zoom.in": return zoomActive(1);
    case "zoom.out": return zoomActive(-1);
    case "zoom.reset": return zoomActive(0);
    case "tab.duplicate": case "tab.close": case "tab.mute": case "tab.pin": case "tab.closeOthers": case "tab.closeRight":
      return void tabAction(name, String(arg));
    case "page.find": return void (tab.kind === "web" && useFind.setState({ tabId: tab.id }));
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

/** Map a keydown to a command name (when the browser UI itself has focus). */
export function matchShortcut(e: KeyboardEvent): string | null {
  const mod = IS_MAC ? e.metaKey : e.ctrlKey;
  const k = e.key.toLowerCase();
  if (mod && !e.altKey) {
    if (!e.shiftKey) {
      if (k === "t") return "tab.new";
      if (k === "w") return "tab.close";
      if (k === "l") return "omnibox.focus";
      if (k === "r") return "nav.reload";
      if (k === "d") return "bookmark.toggle";
      if (k === ",") return "page.settings";
      if (k === "j") return "page.downloads";
      if (k === "h") return "page.history";
      if (k === "f") return "page.find";
      if (k === "=" || k === "+") return "zoom.in";
      if (k === "-") return "zoom.out";
      if (k === "0") return "zoom.reset";
      if (k === "tab" || k === "pagedown") return "tab.next";
      if (k === "pageup") return "tab.prev";
      if (/^[1-9]$/.test(k)) return `tab.select.${k}`;
    } else {
      if (k === "t") return "tab.reopen";
      if (k === "tab") return "tab.prev";
      if (k === "a") return "ws.open";
      if (k === "b") return "bookmarks.toggle";
      if (k === "n") return "tab.private";
    }
  } else if (e.altKey && !mod && !e.shiftKey) {
    if (e.key === "ArrowLeft") return "nav.back";
    if (e.key === "ArrowRight") return "nav.forward";
  } else if (!mod && !e.altKey && !e.shiftKey) {
    if (e.key === "F5") return "nav.reload";
    if (e.key === "F6") return "omnibox.focus";
    if (e.key === "F12") return "devtools";
  }
  return null;
}

const M = IS_MAC ? "⌘" : "Ctrl";
const S = IS_MAC ? "⇧" : "Shift";
const A = IS_MAC ? "⌥" : "Alt";

export const SHORTCUT_LIST: { label: string; keys: string[] }[] = [
  { label: "New tab", keys: [M, "T"] },
  { label: "Close tab", keys: [M, "W"] },
  { label: "Reopen closed tab", keys: [M, S, "T"] },
  { label: "Next / previous tab", keys: [M, "Tab"] },
  { label: "Jump to tab 1–8 (9 = last)", keys: [M, "1–9"] },
  { label: "Focus address bar", keys: [M, "L"] },
  { label: "Back / forward", keys: [A, "← →"] },
  { label: "Reload", keys: [M, "R"] },
  { label: "Bookmark this page", keys: [M, "D"] },
  { label: "Open AI panes and focus the prompt", keys: [M, S, "A"] },
  { label: "Send prompt to all open panes", keys: [M, "↵"] },
  { label: "Downloads", keys: [M, "J"] },
  { label: "Zoom in, out, reset", keys: [M, "+ / - / 0"] },
  { label: "Find in page", keys: [M, "F"] },
  { label: "New private tab", keys: [M, S, "N"] },
  { label: "History", keys: [M, "H"] },
  { label: "Show or hide bookmarks bar", keys: [M, S, "B"] },
  { label: "Settings", keys: [M, ","] },
  { label: "Developer tools", keys: ["F12"] },
];
export const MOD_LABEL = M;

/**
 * Re-trigger a download. Webviews have no "resume", so we visit the URL again in a
 * background tab (which starts the download) and close that tab once it has fired.
 */
export function retryDownload(url: string) {
  void useApp.getState().newTab({ url, background: true }).then((id) => {
    if (!id) return;
    setTimeout(() => {
      const t = useApp.getState().tabs.find((x) => x.id === id);
      if (t && t.url === url) void useApp.getState().closeTab(id);
    }, 12_000);
  });
}
