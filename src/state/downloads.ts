import { create } from "zustand";
import { call, on } from "../lib/tauri";
import type { Download } from "../types";

export const useDownloads = create<{ items: Download[] }>(() => ({ items: [] }));

const sorted = (items: Download[]) => [...items].sort((a, b) => b.started - a.started);

let wired = false;
export async function hydrateDownloads() {
  const list = await call<Download[]>("downloads_list");
  useDownloads.setState({ items: sorted(list ?? []) });
  if (wired) return;
  wired = true;
  await on<Download>("download://update", (d) => {
    const cur = useDownloads.getState().items;
    const i = cur.findIndex((x) => x.id === d.id);
    const next = i >= 0 ? cur.map((x, j) => (j === i ? d : x)) : [d, ...cur];
    useDownloads.setState({ items: sorted(next) });
  });
  await on<{ id: string }>("download://removed", ({ id }) => {
    useDownloads.setState({ items: useDownloads.getState().items.filter((x) => x.id !== id) });
  });
}

export const activeDownloads = (items: Download[]) => items.filter((d) => d.state === "progress");
