// The card that appears when the pointer rests on a tab. Native pages draw over the interface, so in
// the app it is drawn by the popout window, which shows it without taking the keyboard. The page
// underneath is never touched.
import { useLayoutEffect } from "react";
import { create } from "zustand";
import { hostOf, internalUrlFor } from "../lib/url";
import { IS_TAURI } from "../lib/tauri";
import { closeTabCard, openTabCard, useOverlay } from "../state/overlay";
import { useApp } from "../state/store";
import { useThumbs } from "../state/thumbs";
import { TabCard } from "./TabCard";

const DELAY = 600;
const WIDTH = 260;

const usePreview = create<{ at: { id: string; left: number; top: number } | null }>(() => ({ at: null }));

let timer: ReturnType<typeof setTimeout> | undefined;
let pending = 0;

function cardFor(id: string) {
  const tab = useApp.getState().tabs.find((t) => t.id === id);
  if (!tab) return null;
  const web = tab.kind === "web";
  return { title: tab.title || "New Tab", sub: web ? hostOf(tab.url) : internalUrlFor(tab.kind), picture: web ? useThumbs.getState().by[id] : undefined };
}

export function hidePreview() {
  clearTimeout(timer);
  pending++;
  if (!usePreview.getState().at) return;
  usePreview.setState({ at: null });
  if (IS_TAURI) closeTabCard();
}

async function show(id: string, el: HTMLElement) {
  const card = cardFor(id);
  if (!card || !el.isConnected || useApp.getState().blockers.length || useOverlay.getState().open) return;
  const turn = ++pending;
  const rect = el.getBoundingClientRect();
  const at = { id, left: Math.max(8, Math.min(rect.left, window.innerWidth - WIDTH - 8)), top: rect.bottom + 6 };
  usePreview.setState({ at });
  if (!IS_TAURI) return;
  await openTabCard(at.left, at.top, card).catch(() => {});
  // the pointer left while it was opening, and the request to close may have overtaken this one
  if (turn !== pending && !usePreview.getState().at) closeTabCard();
}

export function previewTab(id: string, el: HTMLElement) {
  clearTimeout(timer);
  timer = setTimeout(() => void show(id, el), usePreview.getState().at ? 0 : DELAY);
}

export function TabPreview() {
  const at = usePreview((s) => s.at);
  const open = useApp((s) => s.tabs.some((t) => t.id === at?.id));
  // the tab under the pointer can close (middle-click) without the pointer leaving the strip
  useLayoutEffect(() => {
    if (at && !open) hidePreview();
  }, [at, open]);
  const card = at && !IS_TAURI ? cardFor(at.id) : null;
  return card && at ? <TabCard {...card} style={{ left: at.left, top: at.top, width: WIDTH }} /> : null;
}
