import { timed } from "../lib/timing";
import { create } from "zustand";
import { IS_TAURI, call, emitApp, on } from "../lib/tauri";
import { useApp } from "./app-ref";

export type OverlayView = "downloads" | "settings" | "menu" | "bookmark" | "context" | "dialog" | "profiles" | "extensions" | "tabcard";

/** Panel sizes; the window adds a 16px shadow margin on the sides and 28px at the bottom. */
const SIZE: Record<OverlayView, { w: number; h: number }> = {
  downloads: { w: 412, h: 440 },
  settings: { w: 392, h: 784 }, // the most it needs: a panel is only as tall as what is in it
  menu: { w: 292, h: 0 }, // height computed from item count
  bookmark: { w: 268, h: 0 },
  context: { w: 292, h: 0 },
  dialog: { w: 400, h: 0 },
  profiles: { w: 268, h: 0 },
  extensions: { w: 300, h: 0 },
  tabcard: { w: 292, h: 0 },
};

export const useOverlay = create<{ open: OverlayView | null }>(() => ({ open: null }));

export function overlayHeight(view: OverlayView, rows: number, seps: number): number {
  return SIZE[view].h || 8 + 28 + 18 + rows * 32 + seps * 9;
}

/** Popouts whose button is on the left hang from its left edge. */
const FROM_LEFT = new Set<OverlayView>(["profiles"]);

/** Open a popout under `anchor`, right-aligned to it unless listed above. Resolves false if the click was a toggle-off. */
export async function openOverlay(view: OverlayView, anchor: HTMLElement, payload?: { rows?: number; seps?: number; data?: unknown }) {
  const r = anchor.getBoundingClientRect();
  const w = SIZE[view].w;
  const x = Math.max(0, Math.round(FROM_LEFT.has(view) ? r.left - 16 : r.right - w + 16));
  const y = Math.round(r.bottom);
  // never past the end of the window: what does not fit scrolls
  const h = Math.min(overlayHeight(view, payload?.rows ?? 0, payload?.seps ?? 0), Math.max(200, window.innerHeight - y));
  if (!IS_TAURI) {
    const open = useApp.getState().mockOverlay?.view === view;
    useApp.setState({ mockOverlay: open ? null : { view, x, y, w, h, payload } });
    useOverlay.setState({ open: open ? null : view });
    return !open;
  }
  const shown = await timed("Menu opened", () => call<boolean>("overlay_open", { args: { view, x, y, w, h, payload } }));
  useOverlay.setState({ open: shown ? view : null });
  return shown;
}

/** The card for the tab under the pointer: shown without taking the keyboard, and never instead of a menu. */
export async function openTabCard(left: number, top: number, data: { picture?: string; title: string; sub: string }) {
  if (useOverlay.getState().open) return;
  await call("overlay_open", { args: { view: "tabcard", x: Math.max(0, left - 16), y: top - 8, w: SIZE.tabcard.w, h: data.picture ? 290 : 140, payload: { data } } });
}

export const closeTabCard = () => void call("overlay_close", { card: true }).catch(() => {});

export function closeOverlay() {
  if (!IS_TAURI) {
    useApp.setState({ mockOverlay: null });
    useOverlay.setState({ open: null });
    return;
  }
  void call("overlay_close");
}

/** Overlay → UI actions travel as app events (works across the two webviews). */
/** `keep`: the menu stays open, for something pressed several times. */
export function sendAction(view: OverlayView, action: string, data?: unknown, keep = false) {
  emitApp("overlay-action", { view, action, data });
  if (!keep) closeOverlay();
}

export async function initOverlayEvents(handle: (action: string, data: unknown) => void) {
  await on<{ view: string }>("overlay://closed", () => useOverlay.setState({ open: null }));
  await on("overlay://refocus", () => {});
  await on<{ view: OverlayView; action: string; data: unknown }>("overlay-action", (a) => handle(a.action, a.data));
}
