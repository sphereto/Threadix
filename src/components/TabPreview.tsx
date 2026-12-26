// The card that appears when the pointer rests on a tab. Native pages draw over the interface, so
// while the card is up the page is swapped for a still picture of itself.
import { useLayoutEffect } from "react";
import { create } from "zustand";
import { hostOf, internalUrlFor } from "../lib/url";
import { IS_TAURI } from "../lib/tauri";
import { hasView, tabLabel } from "../state/native";
import { usePageShot } from "../state/pageshot";
import { inSessions, useApp } from "../state/store";

const DELAY = 600;
const WIDTH = 260;

const usePreview = create<{ at: { id: string; left: number; top: number } | null }>(() => ({ at: null }));

let timer: ReturnType<typeof setTimeout> | undefined;
let pending = 0;
/** The page had the keyboard when it was swapped out, so it gets it back. */
let pageHadKeys = false;

export function hidePreview() {
  clearTimeout(timer);
  pending++;
  if (!usePreview.getState().at) return;
  usePreview.setState({ at: null });
  useApp.getState().setBlocker("tabpreview", false);
  if (pageHadKeys) useApp.setState((s) => ({ pageFocusNonce: s.pageFocusNonce + 1 }));
}

async function show(id: string, el: HTMLElement) {
  const turn = ++pending;
  const app = useApp.getState();
  const rect = el.getBoundingClientRect();
  const at = { id, left: Math.max(8, Math.min(rect.left, window.innerWidth - WIDTH - 8)), top: rect.bottom + 6 };
  // already up: moving along the strip just changes what it says
  if (usePreview.getState().at) return usePreview.setState({ at });
  if (app.blockers.length) return;
  const active = app.tabs.find((t) => t.id === app.activeId);
  const label = tabLabel(app.activeId);
  const covered = !inSessions(app) && active?.kind === "web" && hasView(label);
  if (covered) {
    await usePageShot.getState().take(label);
    // no picture: better no card than a page that blanks under the pointer
    if (turn !== pending || (IS_TAURI && !usePageShot.getState().src)) return;
  }
  pageHadKeys = covered && !document.hasFocus();
  usePreview.setState({ at });
  app.setBlocker("tabpreview", true);
}

export function previewTab(id: string, el: HTMLElement) {
  clearTimeout(timer);
  timer = setTimeout(() => void show(id, el), usePreview.getState().at ? 0 : DELAY);
}

export function TabPreview() {
  const at = usePreview((s) => s.at);
  const tab = useApp((s) => s.tabs.find((t) => t.id === at?.id));
  // the tab under the pointer can close (middle-click) without the pointer leaving the strip
  useLayoutEffect(() => {
    if (at && !tab) hidePreview();
  }, [at, tab]);
  if (!at || !tab) return null;
  return (
    <div className="tab-card" role="tooltip" style={{ left: at.left, top: at.top, width: WIDTH }}>
      <b>{tab.title || "New Tab"}</b>
      <span>{tab.kind === "web" ? hostOf(tab.url) : internalUrlFor(tab.kind)}</span>
    </div>
  );
}
