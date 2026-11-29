// Pure layout rules, no DOM and no Tauri, so they are easy to test.
import type { Frame, Layout, Session } from "../../lib/api";

export const GAP = 6;

export function columnsFor(layout: Layout): number {
  return layout === "split3" ? 3 : layout === "split2" ? 2 : 1;
}

/**
 * Which sessions are on screen: a window of `cols` neighbours that always contains the active
 * one, moving as little as possible from where it was.
 */
export function windowStart(prevStart: number, activeIndex: number, cols: number, total: number): number {
  const max = Math.max(0, total - cols);
  let start = Math.min(Math.max(prevStart, 0), max);
  if (activeIndex < start) start = activeIndex;
  else if (activeIndex >= start + cols) start = activeIndex - cols + 1;
  return Math.min(Math.max(start, 0), max);
}

export function visibleSessions(sessions: Session[], start: number, cols: number): Session[] {
  return sessions.slice(start, start + cols);
}

/** Equal columns inside `area`, separated by GAP. Sizes are whole pixels. */
export function framesFor(visible: Session[], area: { x: number; y: number; w: number; h: number }): Frame[] {
  const n = visible.length;
  if (n === 0 || area.w < 1 || area.h < 1) return [];
  const colW = (area.w - GAP * (n - 1)) / n;
  return visible.map((s, i) => ({
    id: s.id,
    x: Math.round(area.x + i * (colW + GAP)),
    y: Math.round(area.y),
    w: Math.max(1, Math.round(colW)),
    h: Math.max(1, Math.round(area.h)),
  }));
}
