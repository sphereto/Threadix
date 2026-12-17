import { create } from "zustand";

/** The find bar: which page it searches, and what the engine reported. */
export const useFind = create<{ label: string | null; asked: number; count: number | null; unsupported: boolean }>(() => ({
  label: null,
  asked: 0,
  count: null,
  unsupported: false,
}));

export const openFind = (label: string) => useFind.setState((s) => ({ label, asked: s.asked + 1, count: s.label === label ? s.count : null }));

export function findReport(r: { label: string; count?: number; unsupported?: boolean }) {
  if (r.label !== useFind.getState().label) return;
  useFind.setState(r.unsupported ? { unsupported: true, count: null } : { count: r.count ?? null });
}
