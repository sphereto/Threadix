/**
 * Which page still holds the keyboard after the tab on screen changed.
 *
 * The engine keeps the keyboard on the page you just left, even once it is hidden, until focus.ts has moved it.
 * A key pressed in that gap still comes from you, so it is let through instead of being dropped as coming from a
 * page that is not on screen. That is what made a quick second Ctrl+T need another press.
 */
let holder: string | null = null;
let doneAt = 0; // 0 while the keyboard has not moved yet

/** How long after the keyboard has moved a key from the old page may still arrive (the event travels from the page to here). */
export const GRACE_MS = 250;

export function beginHandover(label: string) {
  holder = label;
  doneAt = 0;
}

export function endHandover(now = Date.now()) {
  if (holder && !doneAt) doneAt = now;
}

export function isHandover(label: string, now = Date.now()) {
  return holder === label && (doneAt === 0 || now - doneAt <= GRACE_MS);
}
