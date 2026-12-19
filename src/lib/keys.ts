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
  return typed;
}

/** Shortcuts that may repeat while the key is held; every other one runs once per press. */
export const REPEATABLE = /^(?:zoom\.|tab\.next$|tab\.prev$)/;

export function shortcutFor(e: KeyLike, isMac: boolean): string | null {
  const mod = isMac ? e.metaKey : e.ctrlKey;
  const k = keyName(e);
  if (mod && !e.altKey) {
    if (!e.shiftKey) {
      switch (k) {
        case "t": return "tab.new";
        case "w": return "tab.close";
        case "l": return "omnibox.focus";
        case "r": return "nav.reload";
        case "d": return "bookmark.toggle";
        case ",": return "page.settings";
        case "j": return "page.downloads";
        case "h": return "page.history";
        case "f": return "page.find";
        case "=": case "+": return "zoom.in";
        case "-": return "zoom.out";
        case "0": return "zoom.reset";
        case "tab": case "pagedown": return "tab.next";
        case "pageup": return "tab.prev";
      }
      if (/^[1-9]$/.test(k)) return `tab.select.${k}`;
    } else {
      switch (k) {
        case "t": return "tab.reopen";
        case "tab": return "tab.prev";
        case "a": return "ws.open";
        case "b": return "bookmarks.toggle";
        case "n": return "tab.private";
        case "=": case "+": return "zoom.in"; // Ctrl and the plus sign, which needs Shift on many layouts
      }
    }
  } else if (e.altKey && !mod && !e.shiftKey) {
    if (e.key === "ArrowLeft") return "nav.back";
    if (e.key === "ArrowRight") return "nav.forward";
  } else if (!mod && !e.altKey && !e.shiftKey) {
    if (e.key === "F5") return "nav.reload";
    if (e.key === "F6") return "omnibox.focus";
    if (e.key === "F12") return "devtools";
  }
  return null;
}
