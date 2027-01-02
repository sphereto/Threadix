// A still picture of the page, shown while something the interface draws hides the native view.
import { create } from "zustand";
import { useLock } from "../features/lock";
import { call } from "../lib/tauri";

interface PageShot {
  /** by view: more than one when AI panes are open side by side */
  by: Record<string, string>;
  take(...labels: string[]): Promise<void>;
}

export const usePageShot = create<PageShot>((set) => ({
  by: {},
  async take(...labels) {
    set({ by: {} });
    const one = async (label: string) => {
      try {
        const src = await call<string | null>("view_snapshot", { label });
        if (!src) return;
        // decode before showing, so hiding the native view never leaves a blank frame
        const img = new Image();
        img.src = src;
        await img.decode().catch(() => {});
        set((s) => ({ by: { ...s.by, [label]: src } }));
      } catch {
        // no picture: the dropdown simply opens over an empty page area
      }
    };
    await Promise.all(labels.map(one));
  },
}));

useLock.subscribe((s) => {
  if (s.status?.unlocked === false) usePageShot.setState({ by: {} });
});
