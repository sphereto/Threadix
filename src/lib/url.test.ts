import assert from "node:assert/strict";
import { test } from "node:test";
import { resolveInput, sameOrigin } from "./url.ts";

const kind = (q: string) => resolveInput(q, "google")?.type;
const url = (q: string) => (resolveInput(q, "google") as { url: string }).url;

test("addresses are opened", () => {
  assert.equal(url("münchen.de"), "https://xn--mnchen-3ya.de/");
  assert.equal(url("192.168.1.1"), "http://192.168.1.1/");
  assert.equal(url("nas:5000"), "http://nas:5000/");
  assert.equal(url("router/"), "http://router/");
  assert.equal(url("localhost:3000"), "http://localhost:3000/");
  assert.equal(url("notes.txt/a"), "https://notes.txt/a");
});

test("words, files and impossible addresses are searched", () => {
  for (const q of ["constructor", "__proto__", "toString", "README.txt", "node.js", "999.1.1.1", "1.2.3", "and/or", "3/4", "a..b", "foo:bar", "data: what is it"]) {
    assert.equal(kind(q), "search", q);
  }
});

test("files and scripts go nowhere, and are not sent to a search engine", () => {
  for (const q of ["file:///C:/Users/me/taxes.pdf", "C:\\Users\\me\\taxes.pdf", "d:/music", "\\\\nas\\private", "javascript:alert(1)", "data:text/html,<b>x"]) {
    assert.equal(resolveInput(q, "google"), null, q);
  }
});

test("names on your own network have no certificate", () => {
  assert.equal(url("printer.local"), "http://printer.local/");
  assert.equal(url("app.localhost:3000/x"), "http://app.localhost:3000/x");
  assert.equal(url("local.example"), "https://local.example/");
});

test("the lock belongs to the page that is there", () => {
  assert.ok(sameOrigin("https://bank.example/login", "https://bank.example/"));
  assert.ok(!sameOrigin("https://bank.example/", "https://evil.example/"));
  assert.ok(!sameOrigin("https://bank.example/", undefined));
});

test("one search with another engine", () => {
  assert.ok(/^https:\/\/www\.bing\.com\/search\?q=red%20cats/.test(url("@bing red cats")));
  assert.equal(kind("@bing"), "search");
});

test("half an emoji does not throw, and $& is kept as typed", () => {
  assert.equal(kind("a\ud83d b"), "search");
  assert.ok(/cost%20%24%26%20now/.test(url("cost $& now")));
});
