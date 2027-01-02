import assert from "node:assert/strict";
import { test } from "node:test";
import { savedText } from "./fit.ts";

const icon = "data:image/png;base64," + "A".repeat(2000);
const make = (pages: number) =>
  ({
    tabs: [{ id: "t1", kind: "web", url: "https://a.example/", title: "A", favicon: icon }],
    bookmarks: Array.from({ length: 10 }, (_, i) => ({ id: `b${i}`, title: "é".repeat(20), url: `https://b${i}.example/`, icon })),
    history: Array.from({ length: pages }, (_, i) => ({ url: `https://h.example/${i}`, title: "x".repeat(100), ts: pages - i, visits: 1 })),
  }) as never;

test("what fits is saved as it is", () => {
  const p = make(5);
  assert.equal(savedText(p), JSON.stringify(p));
});

test("too much: the icons go first, then the oldest pages, never a bookmark", () => {
  const slim = JSON.parse(savedText(make(5), 20_000));
  assert.equal(slim.bookmarks.length, 10);
  assert.equal(slim.bookmarks[0].icon, undefined);
  assert.equal(slim.history.length, 5);

  const text = savedText(make(500), 20_000);
  assert.ok(new TextEncoder().encode(text).length <= 20_000);
  const less = JSON.parse(text);
  assert.equal(less.bookmarks.length, 10);
  assert.ok(less.history.length > 0);
  assert.equal(less.history[0].url, "https://h.example/0", "the newest stays");
});
