import { test } from "node:test";
import assert from "node:assert/strict";
import { median, record, timed, useTimings } from "./timing.ts";

test("median of odd and even lists", () => {
  assert.equal(median([5, 1, 3]), 3);
  assert.equal(median([4, 1, 3, 2]), 2.5);
});

test("keeps the newest 30 samples and ignores bad numbers", async () => {
  for (let i = 0; i < 40; i++) record("a", i);
  record("a", Number.NaN);
  record("a", -1);
  const list = useTimings.getState().samples.a;
  assert.equal(list.length, 30);
  assert.equal(list[29], 39);
  await timed("b", async () => 1);
  assert.equal(useTimings.getState().samples.b.length, 1);
});
