// A still picture of the page, shown while the address bar's dropdown hides the native view.
import { create } from "zustand";
import { call } from "../lib/tauri";

interface PageShot {
  label: string;
  src: string | null;
  take(label: string): Promise<void>;
}

export const usePageShot = create<PageShot>((set) => ({
  label: "",
  src: null,
  async take(label) {
    set({ label, src: null });
    try {
      const src = await call<string | null>("view_snapshot", { label });
      if (!src) return;
      // decode before showing, so hiding the native view never leaves a blank frame
      const img = new Image();
      img.src = src;
      await img.decode().catch(() => {});
      set({ label, src });
    } catch {
      // no picture: the dropdown simply opens over an empty page area
    }
  },
}));
