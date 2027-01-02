// Runs init.js against a small fake page and checks what it sends to the backend (T08).
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const source = readFileSync(new URL("./init.js", import.meta.url), "utf8");
const table = JSON.parse(readFileSync(new URL("../../src/shortcuts.json", import.meta.url), "utf8"));

function page({ token = "secret-token", invoke = true, open = () => ({ close() {} }), lateTimers = false, frame = false, block = false } = {}) {
  const calls = [];
  const listeners = {};
  const phases = {}; // the same listeners, told apart by capture and bubble
  const timers = [];
  const target = (name) => ({
    addEventListener: (ev, fn, opts) => {
      (listeners[name + ":" + ev] ||= []).push(fn);
      (phases[name + ":" + ev + (opts === true || opts?.capture ? ":capture" : ":bubble")] ||= []).push(fn);
    },
    removeEventListener() {},
  });
  const document = {
    ...target("document"),
    readyState: "loading",
    title: "T",
    querySelectorAll: () => [],
    querySelector: () => null,
    contains: () => false,
    documentElement: {},
  };
  const window = {
    ...target("window"),
    __TX_CFG: { token, block, trackers: ["tracker.example"], gpc: false, sync: false, keys: table.keys, reserved: table.reserved, repeat: table.repeat, observe: table.observe },
    __TAURI_INTERNALS__: invoke ? { invoke: (cmd, args) => (calls.push({ cmd, args }), Promise.resolve()) } : undefined,
    open,
    document,
    location: { href: "https://example.com/", hostname: "example.com" },
    history: { length: 1 },
    getComputedStyle: () => ({}),
    setTimeout: lateTimers ? (fn) => (timers.push(fn), 1) : (fn) => (fn(), 1),
  };
  window.window = window;
  window.top = frame ? {} : window;
  const sent = [];
  class XMLHttpRequest {
    heard = [];
    readyState = 0;
    open() { this.readyState = 1; }
    send() { sent.push(this); }
    dispatchEvent(e) { this.heard.push(`${e.type}@${this.readyState}`); }
  }
  class Element { setAttribute() {} }
  const sandbox = {
    Element, Event, ProgressEvent: Event, URL,
    window, document, navigator: { platform: "Win32" }, location: window.location, history: window.history,
    Navigator: { prototype: {} }, setTimeout: window.setTimeout, clearTimeout() {}, console, Proxy, Reflect, JSON, Object,
    XMLHttpRequest, fetch: () => Promise.resolve(), getComputedStyle: window.getComputedStyle,
  };
  vm.createContext(sandbox);
  vm.runInContext(source, sandbox);
  return { window, calls, listeners, phases, sent, XMLHttpRequest, flush: () => timers.splice(0).forEach((fn) => fn()) };
}

test("the page script hides its settings and token from the page", () => {
  const { window } = page();
  assert.equal(window.__TX_CFG, undefined);
  assert.ok(window.__tx, "the bridge is there");
});

test("every call to the backend carries the token", () => {
  const { window, calls, listeners } = page();
  for (const fn of listeners["document:DOMContentLoaded"] ?? []) fn();
  for (const fn of listeners["window:load"] ?? []) fn({});
  assert.ok(calls.length > 0, "something was reported");
  for (const c of calls) {
    assert.equal(c.args.token, "secret-token", c.cmd);
    assert.ok(["content_report", "content_shortcut", "content_scroll"].includes(c.cmd));
  }
});

test("a page that replaces invoke afterwards sees nothing", () => {
  const { window, calls, listeners } = page();
  const stolen = [];
  window.__TAURI_INTERNALS__.invoke = (cmd, args) => stolen.push({ cmd, args });
  for (const fn of listeners["window:load"] ?? []) fn({});
  assert.deepEqual(stolen, []);
  assert.ok(calls.length > 0, "the real one still got the report");
});

test("a frame inside the page does not report for the tab", () => {
  const { calls, listeners } = page({ frame: true });
  for (const fn of listeners["window:load"] ?? []) fn({});
  assert.deepEqual(calls, []);
});

test("a blocked request ends like one that failed, and the object can be used again", () => {
  const { XMLHttpRequest, sent } = page({ block: true });
  const x = new XMLHttpRequest();
  x.open("GET", "https://tracker.example/hit");
  x.send();
  assert.deepEqual(x.heard, ["readystatechange@4", "error@4", "loadend@4"]);
  assert.equal(sent.length, 0);
  x.open("GET", "https://example.com/data");
  assert.equal(x.readyState, 1);
  x.send();
  assert.equal(sent.length, 1);
});

// What the browser does with one press of a link: the window first and last, the page's own handlers between.
function click(p, e, pageHandler) {
  const own = { isTrusted: true, defaultPrevented: false, type: "click", button: 0, target: { closest: () => e.a }, preventDefault() { this.defaultPrevented = true; }, ...e };
  for (const fn of p.phases["window:click:capture"] ?? []) fn(own);
  pageHandler?.(own);
  for (const fn of p.phases["window:click:bubble"] ?? []) fn(own);
  return own;
}
const link = { href: "https://other.example/", hasAttribute: () => false, getAttribute: () => "_blank" };

test("a link opens a tab unless the page handled it, even in a handler added last on the window", () => {
  const p = page();
  click(p, { a: link });
  assert.equal(p.calls.filter((c) => c.args.name === "link.open").length, 1);
  const q = page();
  click(q, { a: link }, (e) => e.preventDefault());
  assert.equal(q.calls.filter((c) => c.args.name === "link.open").length, 0);
});

test("with no token nothing is sent", () => {
  const { calls, listeners } = page({ token: "" });
  for (const fn of listeners["window:load"] ?? []) fn({});
  assert.deepEqual(calls, []);
});

// A key press as the page sees it, built from a name in the table such as "ctrl+shift+t".
function keyEvent(combo, { repeat = false, trusted = true } = {}) {
  const parts = combo === "ctrl++" ? ["ctrl", "+"] : combo.split("+");
  const name = combo.endsWith("++") ? "+" : parts.pop();
  const mods = new Set(parts);
  const named = { tab: "Tab", pagedown: "PageDown", pageup: "PageUp", home: "Home", delete: "Delete", escape: "Escape", arrowleft: "ArrowLeft", arrowright: "ArrowRight" };
  let key = name, code = "";
  if (/^[a-z]$/.test(name)) code = "Key" + name.toUpperCase();
  else if (/^[0-9]$/.test(name)) code = "Digit" + name;
  else if (name === ",") code = "Comma";
  else if (name === "=") code = "Equal";
  else if (name === "-") code = "Minus";
  else if (/^f\d+$/.test(name)) { key = name.toUpperCase(); code = key; }
  else if (named[name]) { key = named[name]; code = key; }
  return {
    isTrusted: trusted, isComposing: false, defaultPrevented: false, repeat, key, code,
    ctrlKey: mods.has("ctrl"), metaKey: false, altKey: mods.has("alt"), shiftKey: mods.has("shift"),
    getModifierState: () => false, stopped: false,
    preventDefault() { this.defaultPrevented = true; this.prevented = true; },
    stopPropagation() { this.stopped = true; },
  };
}
const shortcuts = (calls) => calls.filter((c) => c.cmd === "content_shortcut").map((c) => c.args.name);
// A press that nobody in the page touches: the window sees it in the capture phase, then in the bubble phase.
function press(p, combo, opts) {
  const e = keyEvent(combo, opts);
  for (const fn of p.phases["window:keydown:capture"] ?? []) fn(e);
  if (!e.stopped) for (const fn of p.phases["window:keydown:bubble"] ?? []) fn(e);
  p.flush();
  return e;
}

test("every key in the table reaches the app as the command the table names, once", () => {
  for (const [combo, cmd] of Object.entries(table.keys)) {
    const p = page({ lateTimers: true });
    press(p, combo);
    assert.deepEqual(shortcuts(p.calls), [cmd], combo);
  }
});

test("reserved keys never reach the page, and every other key is left to it first", () => {
  for (const [combo, cmd] of Object.entries(table.keys)) {
    const p = page({ lateTimers: true });
    const e = keyEvent(combo);
    for (const fn of p.phases["window:keydown:capture"]) fn(e);
    if (table.reserved.includes(cmd)) {
      assert.equal(e.stopped, true, `${combo}: the page does not see it`);
      assert.equal(shortcuts(p.calls).length, 1, `${combo}: taken at once`);
    } else {
      assert.equal(e.stopped, false, `${combo}: the page sees it`);
      assert.equal(shortcuts(p.calls).length, 0, `${combo}: nothing is sent before the page has had its say`);
    }
  }
});

test("a page that handles a shortcut keeps it (Docs, GitHub, Figma), a page that does not loses it to the browser", () => {
  let p = page({ lateTimers: true });
  let e = keyEvent("ctrl+f");
  for (const fn of p.phases["window:keydown:capture"]) fn(e);
  e.preventDefault(); // the page's own handler
  for (const fn of p.phases["window:keydown:bubble"]) fn(e);
  p.flush();
  assert.deepEqual(shortcuts(p.calls), [], "the page's Ctrl+F wins");

  p = page({ lateTimers: true });
  e = press(p, "ctrl+f");
  assert.deepEqual(shortcuts(p.calls), ["page.find"]);
  assert.equal(e.prevented, true, "and the engine's own find does not also open");

  p = page({ lateTimers: true }); // a page that stops the event before the window sees it, without handling it
  e = keyEvent("ctrl+p");
  for (const fn of p.phases["window:keydown:capture"]) fn(e);
  p.flush();
  assert.deepEqual(shortcuts(p.calls), ["print"], "still settled once the event is done");

  p = page({ lateTimers: true }); // a reserved key is taken even if the page would have handled it
  e = keyEvent("ctrl+t");
  for (const fn of p.phases["window:keydown:capture"]) fn(e);
  assert.deepEqual(shortcuts(p.calls), ["tab.new"]);
});

test("a held key runs once, except the commands the table lets repeat", () => {
  for (const [combo, cmd] of Object.entries(table.keys)) {
    const p = page({ lateTimers: true });
    const e = press(p, combo, { repeat: true });
    const sent = shortcuts(p.calls);
    if (table.repeat.includes(cmd)) assert.deepEqual(sent, [cmd], `${combo} repeats`);
    else assert.deepEqual(sent, [], `${combo} runs once per press`);
    if (!table.observe.includes(cmd) && !table.reserved.includes(cmd)) assert.equal(e.prevented, true, `${combo}: a repeat must not leak to the engine`);
  }
});

test("Esc stops loading but still reaches the page", () => {
  const p = page({ lateTimers: true });
  const e = press(p, "escape");
  assert.deepEqual(shortcuts(p.calls), ["nav.stop"]);
  assert.notEqual(e.prevented, true, "the page still gets its Escape");
});

test("keys that are not shortcuts, typing with an input method, AltGr and scripted events are ignored", () => {
  const p = page({ lateTimers: true });
  press(p, "ctrl+alt+t");
  press(p, "a");
  press(p, "ctrl+t", { trusted: false });
  const ime = keyEvent("ctrl+t"); ime.isComposing = true;
  for (const fn of p.phases["window:keydown:capture"]) fn(ime);
  const altgr = keyEvent("ctrl+alt+q"); altgr.getModifierState = (m) => m === "AltGraph";
  for (const fn of p.phases["window:keydown:capture"]) fn(altgr);
  p.flush();
  assert.deepEqual(shortcuts(p.calls), []);
});

test("a scroll from another pane is applied at once and is not sent back", () => {
  const p = page({ lateTimers: true });
  const el = { nodeType: 1, scrollHeight: 2100, clientHeight: 100, scrollTo(o) { this.went = o; } };
  p.window.document.scrollingElement = el;
  p.window.__tx.config({ sync: true });
  p.window.__tx.scrollTo(0.5);
  assert.deepEqual({ ...el.went }, { top: 1000, behavior: "instant" });
  for (const fn of p.listeners["document:scroll"]) fn({ target: p.window.document });
  assert.deepEqual(p.calls.filter((c) => c.cmd === "content_scroll"), []);
});
