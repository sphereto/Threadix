import assert from "node:assert/strict";
import { test } from "node:test";
import { lostByRestart, updateText, type Update } from "./update.ts";

const u = (x: Partial<Update>): Update => ({ step: "idle", version: null, percent: 0, message: null, page: "", automatic: true, updated: false, ...x });

test("a restart warns only about what does not come back", () => {
  assert.equal(lostByRestart(0, 0), null);
  assert.equal(/stop a download\./.test(lostByRestart(1, 0)!), true);
  assert.equal(/stop 2 downloads and close a private tab\./.test(lostByRestart(2, 1)!), true);
});

test("each step has its own line", () => {
  assert.equal(/0\.3\.0… 42%/.test(updateText(u({ step: "downloading", version: "0.3.0", percent: 42 }))), true);
  assert.equal(/by itself\. Version 0\.3\.0 can/.test(updateText(u({ step: "available", version: "0.3.0", message: "Threadix 0.3.0 could not be installed by itself" }))), true);
  assert.equal(/yourself/.test(updateText(u({ automatic: false }))), true);
  assert.equal(updateText(null), "");
});
