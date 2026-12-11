// Run: node --experimental-strip-types --test src/features/panes/*.test.ts src/state/*.test.ts
import assert from "node:assert/strict";
import { test } from "node:test";
import { GUTTER, MIN_CELL, availableWidth, cellKeys, equalWeights, resizePair, sanitizeWeight, weightsFromWidths, widthsFor } from "./layout.ts";

const sum = (a: number[]) => a.reduce((x, y) => x + y, 0);

test("cellKeys puts the tab page first, then panes in opening order", () => {
  assert.deepEqual(cellKeys([]), ["tab"]);
  assert.deepEqual(cellKeys(["b", "a"]), ["tab", "b", "a"]);
});

test("availableWidth removes one gutter between each pair of cells", () => {
  assert.equal(availableWidth(1000, 1), 1000);
  assert.equal(availableWidth(1000, 3), 1000 - 2 * GUTTER);
  assert.equal(availableWidth(5, 9), 0);
});

test("equal weights split evenly and always add up to the total", () => {
  const w = widthsFor(1000, ["tab", "a", "b"], {});
  assert.equal(sum(w), 1000);
  assert.ok(Math.max(...w) - Math.min(...w) <= 1);
});

test("weights are ratios: scaling every weight changes nothing", () => {
  const a = widthsFor(900, ["tab", "a"], { tab: 2, a: 1 });
  const b = widthsFor(900, ["tab", "a"], { tab: 20, a: 10 });
  assert.deepEqual(a, [600, 300]);
  assert.deepEqual(a, b);
});

test("a missing, zero, negative or non-numeric weight counts as 1", () => {
  assert.equal(sanitizeWeight(undefined), 1);
  assert.equal(sanitizeWeight(0), 1);
  assert.equal(sanitizeWeight(-3), 1);
  assert.equal(sanitizeWeight(NaN), 1);
  assert.equal(sanitizeWeight(Infinity), 1);
  assert.equal(sanitizeWeight("2" as unknown), 1);
  assert.deepEqual(widthsFor(600, ["tab", "a"], { tab: 0, a: -1 }), [300, 300]);
});

test("a cell is held at the minimum and the others share what is left", () => {
  const w = widthsFor(1000, ["tab", "a", "b"], { tab: 1, a: 0.01, b: 1 });
  assert.equal(w[1], MIN_CELL);
  assert.equal(sum(w), 1000);
  assert.ok(Math.abs(w[0] - w[2]) <= 1);
});

test("pinning one cell can push another under the minimum, which is then pinned too", () => {
  const w = widthsFor(800, ["a", "b", "c"], { a: 100, b: 1, c: 1 });
  assert.deepEqual(w, [800 - 2 * MIN_CELL, MIN_CELL, MIN_CELL]);
});

test("when the window cannot fit every minimum, cells share equally instead of overflowing", () => {
  const w = widthsFor(600, ["a", "b", "c"], { a: 5, b: 1, c: 1 });
  assert.equal(sum(w), 600);
  assert.deepEqual(w, [200, 200, 200]);
});

test("degenerate inputs do not throw", () => {
  assert.deepEqual(widthsFor(500, [], {}), []);
  assert.deepEqual(widthsFor(0, ["a", "b"], {}), [0, 0]);
  assert.deepEqual(widthsFor(-10, ["a"], {}), [0]);
});

test("six panes plus the tab page fit a 1280 window without overflow", () => {
  const keys = cellKeys(["1", "2", "3", "4", "5", "6"]);
  const total = availableWidth(1280 - 24, keys.length);
  const w = widthsFor(total, keys, {});
  assert.equal(sum(w), total);
  assert.ok(w.every((x) => x > 100));
});

test("resizePair moves only the two cells beside the divider", () => {
  const next = resizePair([400, 400, 400], 0, 50);
  assert.deepEqual(next, [450, 350, 400]);
  assert.equal(sum(next), 1200);
});

test("resizePair stops at the minimum on both sides", () => {
  assert.deepEqual(resizePair([400, 400], 0, -1000), [MIN_CELL, 800 - MIN_CELL]);
  assert.deepEqual(resizePair([400, 400], 0, 1000), [800 - MIN_CELL, MIN_CELL]);
});

test("resizePair never forces a cell that is already narrow to jump wider", () => {
  const next = resizePair([150, 450], 0, 10);
  assert.equal(next[0], 160);
  assert.equal(sum(next), 600);
  assert.deepEqual(resizePair([150, 450], 0, -50), [150, 450]);
});

test("resizePair ignores a divider that does not exist", () => {
  assert.deepEqual(resizePair([300, 300], 1, 40), [300, 300]);
  assert.deepEqual(resizePair([300], 0, 40), [300]);
  assert.deepEqual(resizePair([300, 300], -1, 40), [300, 300]);
});

test("weightsFromWidths gives ratios with an average of 1, and round-trips through widthsFor", () => {
  const keys = ["tab", "a", "b"];
  const w = weightsFromWidths(keys, [600, 300, 300]);
  assert.deepEqual(w, { tab: 1.5, a: 0.75, b: 0.75 });
  assert.deepEqual(widthsFor(1200, keys, w), [600, 300, 300]);
});

test("weightsFromWidths survives an all-zero row", () => {
  assert.deepEqual(weightsFromWidths(["tab", "a"], [0, 0]), { tab: 1, a: 1 });
});

test("equalWeights resets every key to 1", () => {
  assert.deepEqual(equalWeights(["tab", "a"]), { tab: 1, a: 1 });
});
