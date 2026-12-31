import { KEYS } from "./keys.ts";
import { IS_MAC } from "./tauri.ts";

export const MOD = IS_MAC ? "⌘" : "Ctrl";
const TOKEN: Record<string, string> = {
  ctrl: MOD, shift: IS_MAC ? "⇧" : "Shift", alt: IS_MAC ? "⌥" : "Alt", tab: "Tab", pagedown: "PgDn", pageup: "PgUp", home: "Home", delete: "Del",
  escape: "Esc", arrowleft: "←", arrowright: "→", "=": "+",
};

/** "ctrl+shift+t" → ["Ctrl", "Shift", "T"] */
export function tokens(combo: string): string[] {
  const out: string[] = [];
  let rest = combo;
  for (let m = /^(ctrl|alt|shift)\+(.+)$/.exec(rest); m; m = /^(ctrl|alt|shift)\+(.+)$/.exec(rest)) {
    out.push(TOKEN[m[1]]);
    rest = m[2];
  }
  out.push(TOKEN[rest] ?? (/^f\d+$/.test(rest) ? rest.toUpperCase() : rest.length === 1 ? rest.toUpperCase() : rest));
  return out;
}

/** The first keys of a command, as menus show them: "Ctrl+Shift+T". Empty if it has none. */
export function shortcutText(cmd: string): string {
  const combo = Object.keys(KEYS).find((k) => KEYS[k] === cmd);
  return combo ? tokens(combo).join(IS_MAC ? "" : "+") : "";
}
