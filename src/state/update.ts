import { create } from "zustand";
import { toast } from "../features/panes/toast";
import { isPrivate } from "../lib/private";
import { call, on } from "../lib/tauri";
import { lostByRestart, type Update } from "../lib/update";
import { useApp } from "./app-ref";
import { activeDownloads, useDownloads } from "./downloads";
import { useSettings } from "./settings";

export const useUpdate = create<{ now: Update | null }>(() => ({ now: null }));

const FIRST = 30_000; // not while the browser is starting
const EVERY = 4 * 3600_000;

/** Either window: keeps `useUpdate` true. */
export async function followUpdates() {
  await on<Update>("update://state", (now) => useUpdate.setState({ now }));
  const now = await call<Update>("update_status").catch(() => null);
  if (now) useUpdate.setState({ now });
}

export const checkForUpdate = () => call("update_check");

/** The browser window only. A failed check says nothing by itself: the next one may work. */
export async function initUpdates() {
  await followUpdates();
  const first = useUpdate.getState().now;
  if (first?.updated) toast(`Threadix was updated${first.version ? ` to ${first.version}` : ""}.`, 6000);
  const look = () => {
    if (useSettings.getState().autoUpdate) void checkForUpdate().catch(() => {}); // refused while locked
  };
  setTimeout(look, FIRST);
  setInterval(look, EVERY);
}

let warned = 0;
export function restartToUpdate() {
  const lost = lostByRestart(activeDownloads(useDownloads.getState().items).length, useApp.getState().tabs.filter((t) => isPrivate(t.id)).length);
  if (lost && Date.now() - warned > 10_000) {
    warned = Date.now();
    return toast(lost, 10_000);
  }
  void call("update_restart").catch(toast);
}
