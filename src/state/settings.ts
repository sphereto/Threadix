import { create } from "zustand";
import { hiFor, inkFor } from "../lib/accent";
import { call, on } from "../lib/tauri";
import { DEFAULT_SETTINGS, type Settings } from "../types";

export const useSettings = create<Settings & { hydrated: boolean }>(() => ({ ...DEFAULT_SETTINGS, hydrated: false }));

/** Update settings: applied locally at once, persisted + broadcast by the backend. */
export function patchSettings(patch: Partial<Settings>) {
  useSettings.setState(patch);
  void call("settings_patch", { patch });
}

export function getSettings(): Settings {
  const { hydrated: _h, ...s } = useSettings.getState();
  return s;
}

export function applyAppearance(s: Pick<Settings, "theme" | "accent" | "density">) {
  const root = document.documentElement;
  root.dataset.theme = s.theme;
  root.dataset.density = s.density;
  root.style.setProperty("--ac", s.accent);
  root.style.setProperty("--ac-ink", inkFor(s.accent));
  // strokes and marks stay in the accent's own family (just light enough to see on black); small text needs more
  const hi = hiFor(s.accent, 46), txt = hiFor(s.accent, 68);
  if (hi && txt) {
    root.style.setProperty("--ac-hi-dk", hi);
    root.style.setProperty("--ac-text-dk", txt);
  } else {
    root.style.removeProperty("--ac-hi-dk");
    root.style.removeProperty("--ac-text-dk");
  }
}

let wired = false;
export async function hydrateSettings() {
  const snap = await call<Partial<Settings>>("settings_get");
  useSettings.setState({ ...DEFAULT_SETTINGS, ...(snap ?? {}), hydrated: true });
  applyAppearance(useSettings.getState());
  if (wired) return;
  wired = true;
  useSettings.subscribe((s) => applyAppearance(s));
  await on<Partial<Settings>>("settings://changed", (next) => {
    useSettings.setState({ ...DEFAULT_SETTINGS, ...next });
  });
}
