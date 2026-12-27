// "Leave this page?" before closing a tab. Closing a page view does not run the page's own
// warning, so the page is asked first whether it would have shown one.
import { create } from "zustand";
import { call } from "../lib/tauri";
import { hasView, tabLabel } from "./native";
import { usePageShot } from "./pageshot";
import { useApp } from "./store";

export const useLeave = create<{ asking: { title: string; answer(leave: boolean): void } | null }>(() => ({ asking: null }));

/** Tabs being asked about, so that pressing Ctrl+W again does not close behind the question. */
const busy = new Set<string>();

/** True when the tab may close. */
export async function confirmClose(id: string): Promise<boolean> {
  const tab = useApp.getState().tabs.find((t) => t.id === id);
  if (!tab || tab.kind !== "web" || !hasView(tabLabel(id))) return true;
  if (busy.has(id) || useLeave.getState().asking) return false;
  busy.add(id);
  try {
    const unsaved = await call<boolean>("view_unsaved", { label: tabLabel(id) }).catch(() => false);
    if (!unsaved) return true;
    // show the page in question, as a still picture behind the question
    useApp.getState().activate(id);
    await new Promise((r) => setTimeout(r, 80));
    await usePageShot.getState().take(tabLabel(id));
    await call("ui_focus").catch(() => {});
    const leave = await new Promise<boolean>((answer) => {
      useLeave.setState({ asking: { title: tab.title, answer } });
      useApp.getState().setBlocker("leave", true);
    });
    useLeave.setState({ asking: null });
    useApp.getState().setBlocker("leave", false);
    return leave;
  } finally {
    busy.delete(id);
  }
}
