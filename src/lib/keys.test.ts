import { test } from "node:test";
import assert from "node:assert/strict";
import { KEYS, comboOf, isObserved, isReserved, keyName, repeatCommand, shortcutFor, type KeyLike } from "./keys.ts";
import table from "../shortcuts.json" with { type: "json" };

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

test("a held key runs once, except the commands Chrome lets repeat", () => {
  // Chrome's IsCommandRepeatable: next and previous tab, move tab, find next and previous
  for (const again of ["tab.next", "tab.prev", "tab.move.next", "tab.move.prev", "find.next", "find.prev"]) {
    assert.equal(repeatCommand(again), again, `${again} repeats`);
  }
  for (const once of ["tab.new", "tab.close", "tab.reopen", "tab.private", "nav.reload", "zoom.in", "zoom.out", "bookmark.toggle", "page.find", "ws.open", "tab.select.1", "print", "devtools"]) {
    assert.equal(repeatCommand(once), null, `${once} runs once per press`);
  }
});

test("a page never gets new, close, reopen, next or previous tab; Esc is not swallowed", () => {
  for (const cmd of ["tab.new", "tab.close", "tab.reopen", "tab.next", "tab.prev", "tab.private"]) assert.equal(isReserved(cmd), true, cmd);
  for (const cmd of ["page.find", "print", "nav.reload", "bookmark.toggle", "omnibox.focus"]) assert.equal(isReserved(cmd), false, cmd);
  assert.equal(isObserved("nav.stop"), true);
  assert.equal(isObserved("tab.new"), false);
});

// A key press for a name in the table such as "ctrl+shift+t".
function eventFor(combo: string): KeyLike {
  const plus = combo.endsWith("++");
  const parts = plus ? combo.slice(0, -2).split("+") : combo.split("+");
  const name = plus ? "+" : parts.pop()!;
  const named: Record<string, string> = { tab: "Tab", pagedown: "PageDown", pageup: "PageUp", home: "Home", delete: "Delete", escape: "Escape", arrowleft: "ArrowLeft", arrowright: "ArrowRight" };
  let key = name;
  let code = "";
  if (/^[a-z]$/.test(name)) code = `Key${name.toUpperCase()}`;
  else if (/^[0-9]$/.test(name)) code = `Digit${name}`;
  else if (name === ",") code = "Comma";
  else if (name === "=") code = "Equal";
  else if (name === "-") code = "Minus";
  else if (/^f\d+$/.test(name)) key = code = name.toUpperCase();
  else if (named[name]) key = code = named[name];
  return { key, code, ctrlKey: parts.includes("ctrl"), metaKey: false, altKey: parts.includes("alt"), shiftKey: parts.includes("shift") };
}

test("every key in the table means exactly what the table says", () => {
  for (const [combo, cmd] of Object.entries(KEYS)) {
    assert.equal(comboOf(eventFor(combo), false), combo === "ctrl++" ? "ctrl+=" : combo, combo);
    assert.equal(shortcutFor(eventFor(combo), false), cmd, combo);
  }
});

test("the lists in the table name real commands, and every command shown in Settings has a key", () => {
  const commands = new Set(Object.values(KEYS));
  for (const list of [table.reserved, table.repeat, table.observe]) for (const cmd of list) assert.ok(commands.has(cmd), cmd);
  for (const row of table.rows) assert.ok(commands.has(row.cmd), `${row.label}`);
});

test("the Chrome keys that Threadix handles", () => {
  const chrome: Record<string, string> = {
    "ctrl+t": "tab.new", "ctrl+shift+t": "tab.reopen", "ctrl+w": "tab.close", "ctrl+f4": "tab.close",
    "ctrl+tab": "tab.next", "ctrl+pagedown": "tab.next", "ctrl+shift+tab": "tab.prev", "ctrl+pageup": "tab.prev",
    "ctrl+9": "tab.select.9", "ctrl+shift+pageup": "tab.move.prev", "ctrl+shift+pagedown": "tab.move.next",
    "alt+arrowleft": "nav.back", "alt+arrowright": "nav.forward", "alt+home": "nav.home",
    "f5": "nav.reload", "ctrl+r": "nav.reload", "escape": "nav.stop",
    "ctrl+l": "omnibox.focus", "alt+d": "omnibox.focus", "f6": "omnibox.focus", "ctrl+k": "omnibox.focus", "ctrl+e": "omnibox.focus",
    "ctrl+f": "page.find", "f3": "find.next", "shift+f3": "find.prev", "ctrl+g": "find.next", "ctrl+shift+g": "find.prev",
    "ctrl+d": "bookmark.toggle", "ctrl+shift+d": "bookmark.all", "ctrl+shift+b": "bookmarks.toggle", "ctrl+shift+o": "page.bookmarks",
    "ctrl+h": "page.history", "ctrl+j": "page.downloads", "ctrl+shift+delete": "page.cleardata",
    "ctrl+p": "print", "f11": "page.fullscreen", "f12": "devtools", "ctrl+shift+i": "devtools", "ctrl+shift+j": "devtools",
    "ctrl+0": "zoom.reset", "ctrl+-": "zoom.out", "ctrl+=": "zoom.in", "ctrl+shift+n": "tab.private",
  };
  for (const [combo, cmd] of Object.entries(chrome)) assert.equal(KEYS[combo], cmd, combo);
});
