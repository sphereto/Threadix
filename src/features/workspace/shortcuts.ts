// Keyboard shortcuts, as pure functions. Keep in step with src-tauri/src/shortcuts.rs, which
// handles the same keys while a chat page (not this UI) has focus.
import type { ShortcutEvent } from "../../lib/api";

export interface KeyLike {
  key: string;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
  metaKey: boolean;
}

export function shortcutFor(e: KeyLike): ShortcutEvent | null {
  if (!e.ctrlKey || e.altKey || e.metaKey) return null;
  const k = e.key;
  if (k === "Tab") return { action: e.shiftKey ? "prev_tab" : "next_tab" };
  if (k === "l" || k === "L") return { action: e.shiftKey ? "lock" : "focus_address" };
  if (e.shiftKey) return null;
  if (k === "h" || k === "H") return { action: "history" };
  if (k === "t" || k === "T") return { action: "new_tab" };
  if (k >= "1" && k <= "9" && k.length === 1) return { action: "select_tab", index: Number(k) - 1 };
  return null;
}

/** The session after (dir = 1) or before (dir = -1) the active one, wrapping around. */
export function stepTab(ids: string[], activeId: string | null, dir: 1 | -1): string | null {
  if (ids.length === 0) return null;
  const i = activeId ? ids.indexOf(activeId) : -1;
  if (i === -1) return ids[0] ?? null;
  return ids[(i + dir + ids.length) % ids.length] ?? null;
}
