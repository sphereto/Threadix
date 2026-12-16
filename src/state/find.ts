import { create } from "zustand";

/** The tab the app's own find bar is open for. */
export const useFind = create<{ tabId: string | null }>(() => ({ tabId: null }));
