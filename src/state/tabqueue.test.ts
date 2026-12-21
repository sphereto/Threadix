import { test } from "node:test";
import assert from "node:assert/strict";
import { inTurn, tabsBusy } from "./tabqueue.ts";

const later = (ms: number) => new Promise((r) => setTimeout(r, ms));

test("tabs are made one after the other, in the order asked", async () => {
  const log: string[] = [];
  const job = (name: string, ms: number) => () => (log.push(`${name} start`), later(ms).then(() => (log.push(`${name} end`), name)));
  const all = await Promise.all([inTurn(job("a", 20)), inTurn(job("b", 1)), inTurn(job("c", 1))]);
  assert.deepEqual(all, ["a", "b", "c"]);
  assert.deepEqual(log, ["a start", "a end", "b start", "b end", "c start", "c end"]);
});

test("busy while a tab is being made, free afterwards, and a failure does not block the next", async () => {
  assert.equal(tabsBusy(), false);
  const failing = inTurn(async () => {
    await later(5);
    throw new Error("boom");
  });
  assert.equal(tabsBusy(), true, "a held key's repeats are skipped now");
  await assert.rejects(failing, /boom/);
  assert.equal(await inTurn(async () => "next"), "next");
  assert.equal(tabsBusy(), false);
});
