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

/** A dark accent (like the default maroon) disappears as a thin line or text on black, so strokes use a lightened sibling. */
function hiFor(hex: string, lightness: number): string | null {
  const n = parseInt(hex.slice(1), 16);
  const r = ((n >> 16) & 255) / 255, g = ((n >> 8) & 255) / 255, b = (n & 255) / 255;
  const lin = [r, g, b].map((c) => (c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4)));
  if (0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2] > 0.2) return null; // already readable on dark
  const max = Math.max(r, g, b), min = Math.min(r, g, b), l = (max + min) / 2, d = max - min;
  const s = d === 0 ? 0 : d / (1 - Math.abs(2 * l - 1));
  let h = 0;
  if (d) h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return `hsl(${Math.round(((h * 60) + 360) % 360)} ${Math.round(Math.min(1, s * 1.05) * 100)}% ${lightness}%)`;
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
