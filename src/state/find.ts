import { create } from "zustand";

/** The find bar: which page it searches, and what the engine reported. */
export const useFind = create<{ label: string | null; asked: number; count: number | null; index: number; unsupported: boolean; step: { n: number; dir: 1 | -1 } }>(() => ({
  label: null,
  asked: 0,
  count: null,
  index: -1,
  unsupported: false,
  step: { n: 0, dir: 1 },
}));

/** F3 / Ctrl+G (and with Shift): the next or previous match; with the bar closed they open it, as in Chrome. */
export function findStep(dir: 1 | -1, label: string) {
  if (useFind.getState().label !== label) return openFind(label);
  useFind.setState((s) => ({ step: { n: s.step.n + 1, dir } }));
}

export const openFind = (label: string) => useFind.setState((s) => ({ label, asked: s.asked + 1, count: s.label === label ? s.count : null }));

export function findReport(r: { label: string; count?: number; index?: number; unsupported?: boolean }) {
  if (r.label !== useFind.getState().label) return;
  useFind.setState(r.unsupported ? { unsupported: true, count: null } : { count: r.count ?? null, index: r.index ?? -1 });
}
