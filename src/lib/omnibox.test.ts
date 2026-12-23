import assert from "node:assert/strict";
import { test } from "node:test";
import { inlineCompletion, matchHistory, maySuggest } from "./omnibox.ts";

const now = Date.now();
const h = (url: string, visits: number, daysAgo = 0, title = "") => ({ url, title, visits, ts: now - daysAgo * 86_400_000 });

const history = [h("https://www.github.com/me/repo", 9), h("https://gitlab.com/", 2), h("https://gmail.com/", 1, 200)];

test("a few letters fill in the most used site, keeping what was typed", () => {
  const c = inlineCompletion("GiT", history, [], now);
  assert.equal(c?.text, "GiThub.com");
  assert.equal(c?.url, "https://www.github.com/");
});

test("a slash completes a path, and unvisited bookmarks count", () => {
  assert.equal(inlineCompletion("github.com/m", history, [], now)?.url, "https://www.github.com/me/repo");
  assert.equal(inlineCompletion("exa", [], [{ id: "1", url: "https://example.com/", title: "E" }], now)?.text, "example.com");
});

test("searches are left alone", () => {
  assert.equal(inlineCompletion("how to", history, [], now), null);
  assert.equal(inlineCompletion("zzz", history, [], now), null);
});

test("history needs every word and ranks by use", () => {
  const list = [h("https://a.com/x", 1, 0, "fix iphone screen"), h("https://b.com/y", 8, 0, "iphone fix"), h("https://c.com/", 3, 0, "iphone")];
  assert.deepEqual(matchHistory("fix iph", list, 5, now).map((e) => e.url), ["https://b.com/y", "https://a.com/x"]);
});

test("ordinary searches may be suggested; addresses and private-looking text stay local", () => {
  assert.equal(maySuggest("how to fix your iph", "google"), true);
  for (const t of ["github.com/me", "localhost:3000", "https://a.b/?token=1", "me@mail.com", "file/path", "x".repeat(121)])
    assert.equal(maySuggest(t, "google"), false, t);
});
