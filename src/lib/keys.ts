import table from "../shortcuts.json" with { type: "json" };

/** The parts of a keyboard event that shortcuts look at (so tests need no real events). */
export interface KeyLike {
  key: string;
  code?: string;
  ctrlKey: boolean;
  metaKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
}

const PUNCTUATION: Record<string, string> = { Comma: ",", Equal: "=", NumpadAdd: "=", Minus: "-", NumpadSubtract: "-" };

/**
 * The key a shortcut means, whatever the keyboard layout. Digits and punctuation come from the
 * physical key (on a French layout the digit row needs Shift, so the typed character is wrong),
 * letters from what is typed, falling back to the physical key on layouts that are not Latin.
 */
export function keyName(e: Pick<KeyLike, "key" | "code">): string {
  const code = e.code ?? "";
  const digit = /^(?:Digit|Numpad)([0-9])$/.exec(code);
  if (digit) return digit[1];
  if (PUNCTUATION[code]) return PUNCTUATION[code];
  const typed = (e.key ?? "").toLowerCase();
  if (/^[a-z]$/.test(typed)) return typed;
  const letter = /^Key([A-Z])$/.exec(code);
  if (letter) return letter[1].toLowerCase();
  return typed === "+" ? "=" : typed === "esc" ? "escape" : typed; // the plus sign needs Shift on many layouts
}

/**
 * The shortcut table (src/shortcuts.json) is the only place keys are mapped to commands. Pages (init.js, through the
 * backend) and the backend's allow-list read the same file, so a key means the same everywhere. The rules are Chrome's:
 *  - reserved: new, close and reopen tab, next and previous tab, private tab. A page never sees these keys.
 *  - everything else goes to the page first, and runs only if the page leaves the key alone.
 *  - a held key runs once, except the few commands in `repeat` (as Chrome's IsCommandRepeatable).
 */
export const KEYS: Readonly<Record<string, string>> = table.keys;
const RESERVED = new Set<string>(table.reserved);
const REPEAT = new Set<string>(table.repeat);
const OBSERVE = new Set<string>(table.observe);

export const isReserved = (cmd: string) => RESERVED.has(cmd);
/** Commands that never swallow the key (Esc stops loading but still reaches the page). */
export const isObserved = (cmd: string) => OBSERVE.has(cmd);

/** What to run when a shortcut repeats because its key is held, or null to ignore the repeat. */
export function repeatCommand(cmd: string): string | null {
  return REPEAT.has(cmd) ? cmd : null;
}

/** The table's name for a key press, e.g. "ctrl+shift+t" (Cmd counts as Ctrl on a Mac). */
export function comboOf(e: KeyLike, isMac: boolean): string {
  const mod = isMac ? e.metaKey : e.ctrlKey;
  return (mod ? "ctrl+" : "") + (e.altKey ? "alt+" : "") + (e.shiftKey ? "shift+" : "") + keyName(e);
}

export function shortcutFor(e: KeyLike, isMac: boolean): string | null {
  const combo = comboOf(e, isMac);
  return Object.prototype.hasOwnProperty.call(KEYS, combo) ? KEYS[combo] : null;
}
