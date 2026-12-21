import { test } from "node:test";
import assert from "node:assert/strict";
import { GRACE_MS, beginHandover, endHandover, isHandover } from "./handover.ts";

test("keys from the page just left are let through until the keyboard has moved, and a moment after", () => {
  beginHandover("tab-a");
  assert.equal(isHandover("tab-a", 1000), true, "keyboard has not moved yet");
  assert.equal(isHandover("tab-b", 1000), false, "another page never counts");
  endHandover(2000);
  assert.equal(isHandover("tab-a", 2000 + GRACE_MS), true, "a key still travelling from the page");
  assert.equal(isHandover("tab-a", 2000 + GRACE_MS + 1), false, "later keys are not from a page that is hidden");
});

test("a later change of tab starts a new handover", () => {
  beginHandover("tab-a");
  endHandover(10);
  beginHandover("tab-c");
  assert.equal(isHandover("tab-a", 11), false);
  assert.equal(isHandover("tab-c", 11), true);
});
