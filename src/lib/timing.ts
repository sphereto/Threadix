import { create } from "zustand";

const KEEP = 30;

/** How long things took in this session, in milliseconds. Only numbers and fixed names: never an address. */
export const useTimings = create<{ samples: Record<string, number[]> }>(() => ({ samples: {} }));

export function record(name: string, ms: number) {
  if (!Number.isFinite(ms) || ms < 0) return;
  const value = Math.round(ms * 10) / 10;
  useTimings.setState((s) => ({ samples: { ...s.samples, [name]: [...(s.samples[name] ?? []), value].slice(-KEEP) } }));
}

/** Runs `work` and records how long it took, whether it succeeds or fails. */
export async function timed<T>(name: string, work: () => Promise<T>): Promise<T> {
  const start = performance.now();
  try {
    return await work();
  } finally {
    record(name, performance.now() - start);
  }
}

export function median(list: number[]): number {
  const sorted = [...list].sort((a, b) => a - b);
  const mid = sorted.length >> 1;
  return sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
}
