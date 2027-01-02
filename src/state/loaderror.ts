import { create } from "zustand";
import { useApp } from "./store";

export interface LoadError {
  kind: "certificate" | "dns" | "offline" | "connect" | "timeout" | "response";
  url: string; // the tab's address when it failed: any other address hides the error
}

export const useLoadError = create<{ errors: Record<string, LoadError> }>(() => ({ errors: {} }));

/** `heading`: the address that failed, which the tab shows with the error. */
export function showLoadError({ label, kind }: { label: string; kind: LoadError["kind"] }, heading?: string) {
  const id = label.slice("tab-".length);
  const tab = useApp.getState().tabs.find((t) => t.id === id);
  const url = (tab && heading) || tab?.url;
  if (url && url !== tab?.url) useApp.getState().patchTab(id, { url });
  if (url) useLoadError.setState((s) => ({ errors: { ...s.errors, [id]: { kind, url } } }));
}

export function clearLoadError(label: string) {
  const id = label.slice("tab-".length);
  useLoadError.setState((s) => {
    if (!s.errors[id]) return s;
    const errors = { ...s.errors };
    delete errors[id];
    return { errors };
  });
}
