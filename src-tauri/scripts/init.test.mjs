// Runs init.js against a small fake page and checks what it sends to the backend (T08).
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const source = readFileSync(new URL("./init.js", import.meta.url), "utf8");

function page({ token = "secret-token", invoke = true, open = () => ({ close() {} }) } = {}) {
  const calls = [];
  const listeners = {};
  const target = (name) => ({
    addEventListener: (ev, fn) => ((listeners[name + ":" + ev] ||= []).push(fn)),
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
    __TX_CFG: { token, block: false, gpc: false, sync: false },
    __TAURI_INTERNALS__: invoke ? { invoke: (cmd, args) => (calls.push({ cmd, args }), Promise.resolve()) } : undefined,
    open,
    document,
    location: { href: "https://example.com/" },
    history: { length: 1 },
    getComputedStyle: () => ({}),
    setTimeout: (fn) => (fn(), 1),
  };
  window.window = window;
  const sandbox = {
    window, document, navigator: { platform: "Win32" }, location: window.location, history: window.history,
    Navigator: { prototype: {} }, setTimeout: window.setTimeout, clearTimeout() {}, console, Proxy, Reflect, JSON, Object,
    XMLHttpRequest: function () {}, fetch: () => Promise.resolve(), getComputedStyle: window.getComputedStyle,
  };
  vm.createContext(sandbox);
  vm.runInContext(source, sandbox);
  return { window, calls, listeners };
}

test("the page script hides its settings and token from the page", () => {
  const { window } = page();
  assert.equal(window.__TX_CFG, undefined);
  assert.ok(window.__tx, "the bridge is there");
});

test("closePopups closes the popups this page opened, once each", () => {
  const closed = [];
  const { window } = page({ open: () => ({ close: () => closed.push(1) }) });
  window.open("https://example.com/login", "x", "width=400,height=500");
  window.open("https://example.com/other");
  window.__tx.closePopups();
  assert.equal(closed.length, 2);
  window.__tx.closePopups();
  assert.equal(closed.length, 2, "nothing is closed twice");
});

test("a popup that cannot be closed does not stop the others", () => {
  const closed = [];
  let n = 0;
  const { window } = page({ open: () => (++n === 1 ? { close() { throw new Error("no"); } } : { close: () => closed.push(1) }) });
  window.open("https://a.example/");
  window.open("https://b.example/");
  window.__tx.closePopups();
  assert.equal(closed.length, 1);
});

test("a blocked window.open still returns null to the page", () => {
  const { window } = page({ open: () => null });
  assert.equal(window.open("https://example.com/"), null);
  window.__tx.closePopups();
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

test("with no token nothing is sent", () => {
  const { calls, listeners } = page({ token: "" });
  for (const fn of listeners["window:load"] ?? []) fn({});
  assert.deepEqual(calls, []);
});
