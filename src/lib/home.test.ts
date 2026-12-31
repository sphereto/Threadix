import assert from "node:assert/strict";
import { test } from "node:test";
import { daysUntil, defaultHome, MAX_WIDGETS, moveTo, readHome, sized, timeIn } from "./home.ts";

test("what was saved comes back the same", () => {
  const h = defaultHome();
  h.widgets.push({ id: "n", type: "note", w: 6, h: 2, text: "hi", tint: "#4f63c8" });
  h.wallpaper = "tide";
  assert.deepEqual(JSON.parse(JSON.stringify(readHome(JSON.parse(JSON.stringify(h))))), JSON.parse(JSON.stringify(h)));
});

test("damaged data falls back piece by piece", () => {
  for (const bad of [null, 3, "x", []]) assert.equal(readHome(bad).widgets.length, 6);
  const h = readHome({
    widgets: [null, { id: "a", type: "constructor" }, { id: "b", type: "link", w: 99, h: -4, tint: "red;}", day: "x" }, { id: "b", type: "note" }],
    show: { stats: false, greeting: "no" },
    wallpaper: "url(evil)",
    dim: 500,
    blur: NaN,
  });
  assert.equal(h.widgets.length, 1);
  assert.deepEqual([h.widgets[0].w, h.widgets[0].h, h.widgets[0].tint], [12, 1, undefined]);
  assert.deepEqual([h.show.stats, h.show.greeting, h.wallpaper, h.dim, h.blur], [false, true, "", 80, 0]);
  assert.equal(readHome({ widgets: [] }).widgets.length, 0, "an empty page is a choice");
  assert.equal(readHome({ widgets: Array.from({ length: 99 }, (_, i) => ({ id: String(i), type: "note" })) }).widgets.length, MAX_WIDGETS);
});

test("moving and sizing stay in range", () => {
  assert.deepEqual(moveTo(["a", "b", "c"], 0, 2), ["b", "c", "a"]);
  assert.deepEqual(moveTo(["a", "b"], 1, -5), ["b", "a"]);
  assert.deepEqual(moveTo(["a", "b"], 7, 0), ["a", "b"]);
  const w = sized({ id: "x", type: "note", w: 5, h: 2 }, 1, 9);
  assert.deepEqual([w.w, w.h], [3, 3]);
});

test("a countdown counts calendar days", () => {
  const now = new Date(2026, 11, 31, 23, 59);
  assert.equal(daysUntil("2027-01-01", now), 1);
  assert.equal(daysUntil("2026-12-31", now), 0);
  assert.equal(daysUntil("2026-12-30", now), -1);
  assert.equal(daysUntil("soon", now), null);
});

test("an unknown time zone is not an error", () => {
  assert.equal(timeIn("Mars/Base", new Date(), true), null);
  assert.ok(timeIn("Asia/Tokyo", new Date(), true));
});
