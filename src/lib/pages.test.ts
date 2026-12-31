import assert from "node:assert/strict";
import { test } from "node:test";
import { defaultTitleFor, kindFromWsUrl, wsUrlFor } from "../features/panes/model.ts";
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
