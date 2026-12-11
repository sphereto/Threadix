import assert from "node:assert/strict";
import { test } from "node:test";
import { createRunner } from "./wsync.ts";

type W = { v: number };
function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => ((resolve = res), (reject = rej)));
  return { promise, resolve, reject };
}
const tick = () => new Promise((r) => setTimeout(r, 0));

test("commands run strictly one after another", async () => {
  const log: string[] = [];
  const gates = [deferred<W>(), deferred<W>()];
  let n = 0;
  const r = createRunner<W>(async (cmd) => {
    const i = n++;
    log.push(`start ${cmd}`);
    const w = await gates[i].promise;
    log.push(`end ${cmd}`);
    return w;
  }, () => {});
  const a = r.run("a");
  const b = r.run("b");
  await tick();
  assert.deepEqual(log, ["start a"]);
  gates[0].resolve({ v: 1 });
  await a;
  await tick();
  assert.deepEqual(log, ["start a", "end a", "start b"]);
  gates[1].resolve({ v: 2 });
  await b;
  assert.deepEqual(log, ["start a", "end a", "start b", "end b"]);
});

test("only the answer to the last queued command is applied, so the screen never jumps back", async () => {
  const applied: number[] = [];
  let v = 0;
  const r = createRunner<W>(async () => ({ v: ++v }), (w) => applied.push(w.v));
  await Promise.all([r.run("tab_activate"), r.run("tab_activate"), r.run("tab_activate")]);
  assert.deepEqual(applied, [3]);
  await r.run("tab_activate");
  assert.deepEqual(applied, [3, 4]);
  assert.equal(r.idle(), true);
});

test("a refused command re-reads the workspace once the queue is empty", async () => {
  const applied: string[] = [];
  const r = createRunner<W | string>(
    async (cmd) => {
      if (cmd === "pane_toggle") throw "At most 6 panes can be open at once";
      return cmd === "ws_get" ? "fresh" : "other";
    },
    (w) => applied.push(String(w)),
  );
  await assert.rejects(r.run("pane_toggle"), /At most 6/);
  assert.deepEqual(applied, ["fresh"]);
  assert.equal(r.idle(), true);
});

test("a refused command that is followed by another does not re-read; the last answer wins", async () => {
  const applied: string[] = [];
  const calls: string[] = [];
  const r = createRunner<string>(
    async (cmd) => {
      calls.push(cmd);
      if (cmd === "bad") throw "nope";
      return `answer:${cmd}`;
    },
    (w) => applied.push(w),
  );
  const bad = r.run("bad");
  const good = r.run("good");
  await assert.rejects(bad);
  await good;
  assert.deepEqual(calls, ["bad", "good"]);
  assert.deepEqual(applied, ["answer:good"]);
});

test("a failing re-read leaves the screen alone and still reports the original error", async () => {
  const applied: string[] = [];
  const r = createRunner<string>(
    async () => {
      throw "boom";
    },
    (w) => applied.push(w),
  );
  await assert.rejects(r.run("x"), /boom/);
  assert.deepEqual(applied, []);
  assert.equal(r.idle(), true);
});

test("the queue keeps working after a failure", async () => {
  let fail = true;
  const applied: string[] = [];
  const r = createRunner<string>(
    async (cmd) => {
      if (cmd === "ws_get") return "synced";
      if (fail) {
        fail = false;
        throw "first fails";
      }
      return "ok";
    },
    (w) => applied.push(w),
  );
  await assert.rejects(r.run("a"));
  await r.run("b");
  assert.deepEqual(applied, ["synced", "ok"]);
});
