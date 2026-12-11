import { create } from "zustand";

/** One short message under the toolbar, for things the backend refused ("Too many tabs are open"). */
export const useToast = create<{ message: string | null }>(() => ({ message: null }));

let timer: ReturnType<typeof setTimeout> | undefined;

export function messageOf(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return "Something went wrong.";
}

export function toast(e: unknown, ms = 5000) {
  useToast.setState({ message: messageOf(e) });
  clearTimeout(timer);
  timer = setTimeout(() => useToast.setState({ message: null }), ms);
}

export function dismissToast() {
  clearTimeout(timer);
  useToast.setState({ message: null });
}
