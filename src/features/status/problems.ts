import { create } from "zustand";

export type PageProblem = "crashed" | "stuck";

/** What has gone wrong and not yet been put right (T07). Filled in by `state/native.ts`. */
export const useProblems = create<{
  pages: Record<string, PageProblem>;
  saveFailed: boolean;
  driveMissing: boolean;
  lostOnLock: boolean;
  setPage: (label: string, problem: PageProblem | null) => void;
}>((set) => ({
  pages: {},
  saveFailed: false,
  driveMissing: false,
  lostOnLock: false,
  setPage: (label, problem) =>
    set((s) => {
      const { [label]: _, ...rest } = s.pages;
      return { pages: problem ? { ...rest, [label]: problem } : rest };
    }),
}));
