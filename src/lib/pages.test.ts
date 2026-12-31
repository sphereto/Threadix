import assert from "node:assert/strict";
import { test } from "node:test";
import { defaultTitleFor, kindFromWsUrl, wsUrlFor } from "../features/panes/model.ts";
import { dateGroup } from "./format.ts";
import { PAGES } from "./pages.ts";
import { INTERNAL, resolveInput } from "./url.ts";

test("every page has its own icon and survives a restart", () => {
  const icons = Object.values(PAGES).map((p) => p.icon);
  assert.equal(new Set(icons).size, icons.length);
  for (const kind of ["settings", "downloads", "history", "extensions", "overview"] as const) {
    assert.equal(kindFromWsUrl(wsUrlFor(kind, "")), kind);
    assert.equal(defaultTitleFor(kind, ""), PAGES[kind].title);
    assert.equal(INTERNAL[`threadix://${kind}`], kind);
  }
});

test("Chrome's addresses for its pages open ours", () => {
  assert.deepEqual(resolveInput("chrome://extensions/", "google"), { type: "internal", kind: "extensions" });
  assert.equal(resolveInput("chrome://flags", "google")?.type, "search");
});

test("days have names, then dates, then years", () => {
  const now = new Date(2026, 5, 10, 12).getTime();
  const at = (y: number, m: number, d: number) => dateGroup(new Date(y, m, d, 9).getTime(), now);
  assert.equal(at(2026, 5, 10), "Today");
  assert.equal(at(2026, 5, 9), "Yesterday");
  assert.ok(!at(2026, 5, 1).includes("2026"));
  assert.ok(at(2025, 5, 1).includes("2025"));
  assert.ok(at(2026, 5, 1) !== at(2026, 5, 2));
});
