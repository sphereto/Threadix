// Small pictures of pages for the tab hover card. A page can only be pictured while it is on
// screen, so one is taken after it loads and again as the pointer reaches the tab strip (just
// before you might leave it). Kept in memory only, and dropped on lock.
import { create } from "zustand";
import { useLock } from "../features/lock";
import { call } from "../lib/tauri";
import { hasView, tabLabel } from "./native";
import { inSessions, useApp } from "./store";

const WIDTH = 480;

export const useThumbs = create<{ by: Record<string, string> }>(() => ({ by: {} }));

const taken = new Map<string, number>();

/** Full-size pictures are large; the card needs a fraction of that. */
async function shrink(src: string): Promise<string> {
  const img = new Image();
  img.src = src;
  await img.decode();
  const canvas = document.createElement("canvas");
  canvas.width = Math.min(WIDTH, img.width);
  canvas.height = Math.round((img.height * canvas.width) / img.width);
  canvas.getContext("2d")!.drawImage(img, 0, 0, canvas.width, canvas.height);
  return canvas.toDataURL("image/jpeg", 0.8);
}

export async function keepThumb(id: string, src: string) {
  try {
    const small = await shrink(src);
    const open = new Set(useApp.getState().tabs.map((t) => t.id));
    useThumbs.setState((s) => ({ by: { ...Object.fromEntries(Object.entries(s.by).filter(([k]) => open.has(k))), [id]: small } }));
  } catch {
    // an unreadable picture: the card shows the title alone
  }
}

/** Pictures the tab on screen, if there is a page there to see. */
export async function captureActive() {
  const app = useApp.getState();
  const id = app.activeId;
  const label = tabLabel(id);
  if (app.blockers.length || inSessions(app) || app.activeTab().kind !== "web" || !hasView(label)) return;
  if (performance.now() - (taken.get(id) ?? -Infinity) < 1000) return;
  taken.set(id, performance.now());
  try {
    const src = await call<string | null>("view_snapshot", { label });
    // the engine pictures whatever that page shows, which is still the right page after a switch
    if (src) await keepThumb(id, src);
  } catch {
    // no picture this time
  }
}

useLock.subscribe((s) => {
  if (s.status?.unlocked === false) useThumbs.setState({ by: {} });
});
