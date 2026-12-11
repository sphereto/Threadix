/**
 * Pane row maths (docs/LAYOUT.md, model A). Pure functions, no DOM, so they can be unit-tested.
 *
 * The row is: the active tab's page first, then the open panes. Each cell has a weight (only ratios
 * matter, a missing or invalid weight counts as 1). The interface turns weights into whole pixels here
 * and renders every cell at exactly that width, so the rectangles it measures and sends to the native
 * views are the ones computed here. There is no layout maths in Rust.
 */

/** Narrowest a cell may be, unless the window is too small to give every cell this much. */
export const MIN_CELL = 240;
/** Space between two cells; the draggable divider sits in it. */
export const GUTTER = 12;
/** The key of the active tab's cell in `weights` (see CONTRACT.md, Workspace). */
export const TAB_KEY = "tab";

export function sanitizeWeight(v: unknown): number {
  return typeof v === "number" && Number.isFinite(v) && v > 0 ? v : 1;
}

/** Cell keys left to right: the tab page, then the open panes in the order they were opened. */
export function cellKeys(panes: readonly string[]): string[] {
  return [TAB_KEY, ...panes];
}

/** Space left for cells once the gutters between `cells` cells are taken out of `width`. */
export function availableWidth(width: number, cells: number): number {
  return Math.max(0, Math.floor(width) - Math.max(0, cells - 1) * GUTTER);
}

/** Make whole numbers that add up to exactly `total` (largest remainder, ties go left). */
function roundToTotal(values: number[], total: number): number[] {
  const floors = values.map((v) => Math.floor(v));
  let left = total - floors.reduce((a, b) => a + b, 0);
  const order = values
    .map((v, i) => ({ i, frac: v - Math.floor(v) }))
    .sort((a, b) => b.frac - a.frac || a.i - b.i);
  for (const { i } of order) {
    if (left <= 0) break;
    floors[i] += 1;
    left -= 1;
  }
  return floors;
}

/**
 * Whole-pixel widths for the cells, in the order of `keys`, adding up to `total`.
 * A cell that would be narrower than `min` is held at `min` and the others share the rest.
 * If the window cannot give every cell `min`, the minimum shrinks so that nothing overflows.
 */
export function widthsFor(total: number, keys: readonly string[], weights: Record<string, number>, min = MIN_CELL): number[] {
  const n = keys.length;
  if (n === 0) return [];
  const sum = Math.max(0, Math.floor(total));
  const floor = Math.min(min, Math.floor(sum / n));
  const w = keys.map((k) => sanitizeWeight(weights[k]));
  const pinned = new Array<boolean>(n).fill(false);
  const out = new Array<number>(n).fill(0);
  for (;;) {
    const room = sum - out.reduce((a, v, i) => a + (pinned[i] ? v : 0), 0);
    const free = w.map((_, i) => i).filter((i) => !pinned[i]);
    if (free.length === 0) break;
    const wsum = free.reduce((a, i) => a + w[i], 0);
    const low = free.filter((i) => (room * w[i]) / wsum < floor);
    if (low.length === 0) {
      for (const i of free) out[i] = (room * w[i]) / wsum;
      break;
    }
    for (const i of low) {
      pinned[i] = true;
      out[i] = floor;
    }
  }
  return roundToTotal(out, sum);
}

/**
 * Move the divider after cell `i` by `delta` pixels. Only the two cells next to it change, and neither
 * goes below `min` (a cell that is already narrower than `min` is allowed to stay where it is).
 */
export function resizePair(widths: readonly number[], i: number, delta: number, min = MIN_CELL): number[] {
  const out = widths.slice();
  if (i < 0 || i + 1 >= out.length) return out;
  const pair = out[i] + out[i + 1];
  const loLeft = Math.min(min, out[i]);
  const loRight = Math.min(min, out[i + 1]);
  const left = Math.max(loLeft, Math.min(pair - loRight, Math.round(out[i] + delta)));
  out[i] = left;
  out[i + 1] = pair - left;
  return out;
}

/** Pixel widths back to weights (average 1, four decimals) for `pane_weights_set`. */
export function weightsFromWidths(keys: readonly string[], widths: readonly number[]): Record<string, number> {
  const total = widths.reduce((a, b) => a + b, 0);
  const avg = total / (widths.length || 1) || 1;
  return Object.fromEntries(keys.map((k, i) => [k, Math.round((widths[i] / avg) * 10000) / 10000 || 1]));
}

export function equalWeights(keys: readonly string[]): Record<string, number> {
  return Object.fromEntries(keys.map((k) => [k, 1]));
}
