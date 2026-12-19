import { test } from "node:test";
import assert from "node:assert/strict";
import { keyName, shortcutFor, type KeyLike } from "./keys.ts";

const ev = (o: Partial<KeyLike>): KeyLike => ({ key: "", ctrlKey: true, metaKey: false, altKey: false, shiftKey: false, ...o });

test("letters work on a Latin layout and on a Cyrillic one", () => {
  assert.equal(shortcutFor(ev({ key: "t", code: "KeyT" }), false), "tab.new");
  assert.equal(shortcutFor(ev({ key: "е", code: "KeyT" }), false), "tab.new");
  assert.equal(shortcutFor(ev({ key: "T", code: "KeyT", shiftKey: true }), false), "tab.reopen");
});

test("digits come from the physical key, so a French layout works", () => {
  assert.equal(shortcutFor(ev({ key: "&", code: "Digit1" }), false), "tab.select.1");
  assert.equal(shortcutFor(ev({ key: "à", code: "Digit0" }), false), "zoom.reset");
  assert.equal(shortcutFor(ev({ key: "5", code: "Numpad5" }), false), "tab.select.5");
});

test("zoom and settings keys on different layouts", () => {
  assert.equal(shortcutFor(ev({ key: "+", code: "Equal", shiftKey: true }), false), "zoom.in");
  assert.equal(shortcutFor(ev({ key: "+", code: "NumpadAdd" }), false), "zoom.in");
  assert.equal(shortcutFor(ev({ key: ";", code: "Comma" }), false), "page.settings");
  assert.equal(shortcutFor(ev({ key: "-", code: "Minus" }), false), "zoom.out");
});

test("tab keys, modifiers and keys that are not shortcuts", () => {
  assert.equal(keyName({ key: "Tab", code: "Tab" }), "tab");
  assert.equal(shortcutFor(ev({ key: "Tab", code: "Tab" }), false), "tab.next");
  assert.equal(shortcutFor(ev({ key: "Tab", code: "Tab", shiftKey: true }), false), "tab.prev");
  assert.equal(shortcutFor(ev({ key: "t", code: "KeyT", altKey: true }), false), null);
  assert.equal(shortcutFor(ev({ key: "t", code: "KeyT", ctrlKey: false }), false), null);
  assert.equal(shortcutFor(ev({ key: "F5", code: "F5", ctrlKey: false }), false), "nav.reload");
  assert.equal(shortcutFor(ev({ key: "t", code: "KeyT", ctrlKey: false, metaKey: true }), true), "tab.new");
});
