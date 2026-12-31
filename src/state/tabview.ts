import { dismissToast, toast } from "../features/panes/toast";
import { isPrivate } from "../lib/private";
import { copyText } from "../lib/copy";
import { call } from "../lib/tauri";
import { hostOf } from "../lib/url";
import { nextZoom } from "../lib/zoom";
import { hasView, tabLabel } from "./native";
import { getSettings, patchSettings } from "./settings";
import { useApp } from "./store";

async function setZoom(label: string, factor: number) {
  try {
    const { Webview } = await import("@tauri-apps/api/webview");
    await (await Webview.getByLabel(label))?.setZoom(factor);
  } catch (e) {
    console.warn("zoom failed", label, e);
  }
}

/** Put a tab's remembered zoom and mute back on its page: after a load, or when the page is made again. */
export function applyTabView(id: string, url: string) {
  void setZoom(tabLabel(id), getSettings().zoom[hostOf(url)] ?? 1);
  if (useApp.getState().tabs.find((t) => t.id === id)?.muted) void call("view_mute", { label: tabLabel(id), muted: true });
}

/** Zoom the active page in, out, or back to 100% (0), and remember it for the site. */
export function zoomActive(dir: 1 | -1 | 0) {
  const tab = useApp.getState().activeTab();
  if (tab.kind !== "web" || isPrivate(tab.id)) return; // a saved zoom would name the site
  const host = hostOf(tab.url);
  const zoom = { ...getSettings().zoom };
  const next = dir ? nextZoom(zoom[host] ?? 1, dir) : 1;
  if (next === 1) delete zoom[host];
  else zoom[host] = next;
  patchSettings({ zoom });
  for (const t of useApp.getState().tabs) if (t.kind === "web" && hostOf(t.url) === host) void setZoom(tabLabel(t.id), next);
}

export async function tabAction(action: string, id: string) {
  const s = useApp.getState();
  const from = s.tabs.findIndex((t) => t.id === id);
  const tab = s.tabs[from];
  if (!tab) return;
  if (action === "tab.newRight") void s.newTab({ after: id, private: isPrivate(id) });
  else if (action === "tab.copy") void copyText(tab.url, "Address copied");
  else if (action === "tab.reload") {
    // a tab that has no page yet loads when it is opened anyway
    if (hasView(tabLabel(id))) void call("view_reload", { label: tabLabel(id) });
  } else if (action === "tab.duplicate") void s.newTab({ kind: tab.kind, url: tab.url, title: tab.title, after: id, private: isPrivate(id) });
  else if (action === "tab.close") void s.closeTab(id);
  else if (action === "tab.mute") {
    s.patchTab(id, { muted: !tab.muted });
    void call("view_mute", { label: tabLabel(id), muted: !tab.muted });
  } else if (action === "tab.pin") {
    const to = s.tabs.filter((t) => t.pinned && t.id !== id).length;
    s.patchTab(id, { pinned: !tab.pinned });
    s.moveTab(id, to);
    await s.commitTabMove(id, from);
  } else {
    const rest = action === "tab.closeRight" ? s.tabs.slice(from + 1) : action === "tab.closeLeft" ? s.tabs.slice(0, from) : s.tabs.filter((t) => t.id !== id);
    const had = new Set(s.closed);
    // from the end, so each remembers the place it had
    for (const t of rest.reverse()) {
      // "Stay" on a page with unsaved work ends it: the question is not asked again for the next tab
      if (!t.pinned && useApp.getState().tabs.some((x) => x.id === t.id) && !(await useApp.getState().closeTab(t.id))) break;
    }
    const gone = useApp.getState().closed.filter((x) => !had.has(x));
    if (gone.length < 2) return;
    toast(`Closed ${gone.length} tabs`, 8000, () => {
      dismissToast();
      void (async () => {
        for (const x of gone) await useApp.getState().reopenClosed(x, true);
      })();
    });
  }
}
