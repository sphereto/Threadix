import { call } from "../lib/tauri";
import { isPrivate } from "../lib/private";
import type { IconName } from "../components/Icon";
import { MOD, shortcutText } from "../lib/shortcut-text";
import { viewOrigin } from "./native";
import { openOverlay, overlayHeight, useOverlay } from "./overlay";
import { getSettings } from "./settings";
import { searchUrl } from "../lib/url";
import { useApp } from "./store";

export interface PageMenu {
  label: string;
  x: number;
  y: number;
  editable: boolean;
  link: string;
  selection: string;
  items: { cmd: number; name: string; label: string; enabled: boolean; sep: boolean }[];
}

export interface MenuRow {
  label: string;
  enabled: boolean;
  sep?: boolean;
  icon?: IconName;
  keys?: string;
  pick: { label: string; cmd?: number; extra?: string; value?: string };
}

const ctrl = (key: string) => `${MOD}+${key}`;
/** The engine's own items, by the name it gives them. One not listed is shown without a picture. */
const ENGINE: Partial<Record<string, { icon: IconName; keys?: string }>> = {
  back: { icon: "back", keys: shortcutText("nav.back") },
  forward: { icon: "forward", keys: shortcutText("nav.forward") },
  reload: { icon: "reload", keys: shortcutText("nav.reload") },
  saveAs: { icon: "download" },
  saveLinkAs: { icon: "download" },
  saveImageAs: { icon: "image" },
  copyImage: { icon: "image" },
  copyLinkLocation: { icon: "link" },
  copyImageLocation: { icon: "link" },
  copyLinkToHighlight: { icon: "link" },
  print: { icon: "print", keys: shortcutText("print") },
  undo: { icon: "undo", keys: ctrl("Z") },
  redo: { icon: "redo", keys: ctrl("Y") },
  cut: { icon: "cut", keys: ctrl("X") },
  copy: { icon: "copy", keys: ctrl("C") },
  paste: { icon: "paste", keys: ctrl("V") },
  selectAll: { icon: "check", keys: ctrl("A") },
  inspectElement: { icon: "code" },
  share: { icon: "external" },
};

let waiting: string | null = null;

const finish = (label: string, command: number) => call("context_menu_choose", { label, command });

export async function showPageMenu(m: PageMenu) {
  const tabId = m.label.startsWith("tab-") ? m.label.slice(4) : "";
  const extra = (label: string, icon: IconName, name: string, value: string): MenuRow => ({ label, icon, enabled: true, pick: { label: m.label, extra: name, value } });
  // our own actions are for tabs only: a session's link must not leave its session
  const rows: MenuRow[] = [];
  if (tabId && m.link) {
    if (!isPrivate(tabId)) rows.push(extra("Open link in new tab", "external", "open", m.link));
    rows.push(extra("Open link in private tab", "eyeOff", "private", m.link));
  }
  if (tabId && m.selection) rows.push(extra("Search for selection", "search", isPrivate(tabId) ? "private" : "open", searchUrl(m.selection.slice(0, 500), getSettings().searchEngine)));
  if (tabId && !isPrivate(tabId) && !m.link && !m.selection && !m.editable) rows.push({ ...extra("Bookmark this page", "star", "bookmark", ""), keys: shortcutText("bookmark.toggle") });
  if (rows.length) rows.push({ label: "", enabled: false, sep: true, pick: { label: m.label } });
  for (const i of m.items) {
    if (i.name !== "openLinkInNewWindow") rows.push({ label: i.label, enabled: i.enabled, sep: i.sep, ...ENGINE[i.name], pick: { label: m.label, cmd: i.cmd } });
  }

  const origin = viewOrigin(m.label);
  const scale = window.devicePixelRatio || 1;
  const seps = rows.filter((r) => r.sep).length;
  const count = Math.min(rows.length - seps, Math.floor((window.innerHeight - 60) / 36));
  const h = overlayHeight("context", count, seps);
  let x = origin.x + m.x / scale;
  let y = origin.y + m.y / scale;
  if (x + 292 > window.innerWidth) x = Math.max(0, x - 292);
  if (y + h > window.innerHeight) y = Math.max(0, window.innerHeight - h);
  const anchor = { getBoundingClientRect: () => ({ right: x + 292 - 16, bottom: y }) } as HTMLElement;
  if (useOverlay.getState().open) useOverlay.setState({ open: null });
  waiting = m.label;
  if (!(await openOverlay("context", anchor, { rows: count, seps, data: rows }))) void finish(m.label, -1);
}

// Closed without a choice: tell the engine, after giving a choice time to arrive first.
export function initPageMenu() {
  useOverlay.subscribe((s) => {
    if (s.open === "context") return;
    setTimeout(() => {
      if (waiting && useOverlay.getState().open !== "context") {
        void finish(waiting, -1);
        waiting = null;
      }
    }, 200);
  });
}

export async function pickPageMenu(pick: MenuRow["pick"]) {
  waiting = null;
  if (pick.label === "ui") await call("ui_focus");
  else await call("view_focus", { label: pick.label });
  await finish(pick.label, pick.cmd ?? -1);
  const s = useApp.getState();
  if (pick.extra === "open") void s.newTab({ url: pick.value });
  else if (pick.extra === "private") void s.newTab({ url: pick.value, private: true });
  else if (pick.extra === "bookmark") s.toggleBookmark();
}
