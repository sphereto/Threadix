import { test } from "node:test";
import assert from "node:assert/strict";
import { nextZoom } from "./zoom.ts";

test("zoom moves one step and stops at the ends", () => {
  assert.equal(nextZoom(1, 1), 1.1);
  assert.equal(nextZoom(1, -1), 0.9);
  assert.equal(nextZoom(3, 1), 3);
  assert.equal(nextZoom(0.5, -1), 0.5);
});
