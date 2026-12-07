import { create } from "zustand";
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

/** Pick readable text colour for use on top of the accent. */
function inkFor(hex: string): string {
  const n = parseInt(hex.slice(1), 16);
  const [r, g, b] = [(n >> 16) & 255, (n >> 8) & 255, n & 255].map((v) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.35 ? "#0b0b10" : "#ffffff";
}

export function applyAppearance(s: Pick<Settings, "theme" | "accent" | "density">) {
  const root = document.documentElement;
  root.dataset.theme = s.theme;
  root.dataset.density = s.density;
  root.style.setProperty("--ac", s.accent);
  root.style.setProperty("--ac-ink", inkFor(s.accent));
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
