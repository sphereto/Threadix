import assert from "node:assert/strict";
import { test } from "node:test";
import { putBack, searchHistory, since } from "./history.ts";
import { readSaved } from "../state/saved.ts";
import { clampToPins } from "../features/panes/model.ts";
import { hasWords, maySuggest, scopeOf } from "./omnibox.ts";
import { dayGroup } from "./format.ts";

const h = (url: string, ts: number, title = "") => ({ url, ts, title, visits: 1 });

test("searching history: all words, and one site with those under it", () => {
  const all = [h("https://mail.example.com/a", 1, "Invoice May"), h("https://example.com/b", 3, "Invoice June"), h("https://notexample.com/", 2, "Invoice")];
  assert.deepEqual(searchHistory(all, "site:example.com invoice").map((x) => x.ts), [3, 1]);
  assert.deepEqual(searchHistory(all, "may invoice").map((x) => x.ts), [1]);
});

test("ranges, and undo keeps a newer visit", () => {
  const now = new Date(2026, 5, 10, 15).getTime();
  assert.equal(since("hour", now), now - 3_600_000);
  assert.equal(since("today", now), new Date(2026, 5, 10).getTime());
  assert.deepEqual(putBack([h("a", 9)], [h("a", 1), h("b", 2)], 5).map((x) => [x.url, x.ts]), [["a", 9], ["b", 2]]);
});

test("days: older entries go under their month, a clock set back is today", () => {
  const now = new Date(2026, 5, 20, 12).getTime();
  assert.equal(dayGroup(now + 86_400_000 * 3, now), "Today");
  assert.equal(dayGroup(new Date(2026, 5, 2).getTime(), now), "Earlier this month");
  assert.ok(/2025/.test(dayGroup(new Date(2025, 5, 2).getTime(), now)));
});

test("saved data that cannot be read is never replaced", async () => {
  const writes: string[] = [];
  const write = async (k: string, v: string) => void writes.push(`${k}=${v}`);
  assert.deepEqual(await readSaved(() => Promise.reject(new Error("io")), write, 0), { saved: null, keep: false });
  assert.deepEqual(writes, []);
  assert.deepEqual(await readSaved(async () => "{half", write, 0), { saved: null, keep: true });
  assert.deepEqual(writes, ["app-damaged={half"]);
  assert.deepEqual(await readSaved(async () => "{half", () => Promise.reject(new Error("full")), 0), { saved: null, keep: false });
  let n = 0;
  const flaky = async () => { if (n++ < 1) throw new Error("busy"); return '{"closed":[]}'; };
  assert.deepEqual(await readSaved(flaky, write, 0), { saved: { closed: [] }, keep: true });
  assert.deepEqual(await readSaved(async () => null, write, 0), { saved: null, keep: true });
});

test("pinned tabs stay in front", () => {
  const tabs = [{ id: "a", pinned: true }, { id: "b", pinned: true }, { id: "c" }, { id: "d" }];
  assert.equal(clampToPins(tabs, "d", 0), 2);
  assert.equal(clampToPins(tabs, "a", 3), 1);
  assert.equal(clampToPins(tabs, "new", 1), 2);
});

test("@history looks in one place and is never sent out for suggestions", () => {
  assert.deepEqual(scopeOf("@history Red cats"), { scope: "history", words: ["red", "cats"] });
  assert.deepEqual(scopeOf("@tabs"), { scope: "tabs", words: [] });
  assert.equal(scopeOf("@historyx"), null);
  assert.equal(scopeOf("me@history.com"), null);
  assert.equal(maySuggest("@history my illness", "google"), false);
  assert.ok(hasWords("Red Cats", ["cat", "red"]));
});
