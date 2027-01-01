import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import vm from "node:vm";

const SRC = readFileSync(new URL("./extension.js", import.meta.url), "utf8");
const ME = "chrome-extension://abc/popup.html";
const tab = (id, url, more = {}) => ({ id, url, active: true, windowId: id * 10, ...more });
const TABS = [tab(1, "http://tauri.localhost/"), tab(2, "http://tauri.localhost/"), tab(3, "https://bank.example/login"), tab(4, "https://news.example/a"), tab(5, ME)];

function run(at, tabs = TABS) {
  const opened = [];
  const location = { href: ME, origin: "chrome-extension://abc" };
  const win = { open: (u) => opened.push(u) };
  const chrome = {
    tabs: {
      query: async (q) => tabs.filter((t) => !q.url || t.url.startsWith(q.url)),
    },
    windows: {},
    runtime: { getManifest: () => ({ options_ui: { page: "o.html" } }), getURL: (p) => "chrome-extension://abc/" + p },
  };
  const ctx = vm.createContext({ chrome, location, window: win, URL, Set, Promise });
  vm.runInContext(`(${SRC.replace(/;?\s*$/, "")})(${JSON.stringify(at)})`, ctx);
  return { chrome, opened, location, win, tabs };
}
const ids = (list) => Array.from(list, (t) => t.id);

test("the current tab is the page you are on, however it is asked for", async () => {
  const { chrome } = run({ popup: true, url: "https://bank.example/login" });
  for (const q of [{ active: true, currentWindow: true }, { active: true }, { active: true, lastFocusedWindow: true }, { active: true, windowId: -2 }, { highlighted: true, currentWindow: true }])
    assert.deepEqual(ids(await chrome.tabs.query(q)), [3], JSON.stringify(q));
  assert.deepEqual(await new Promise((r) => chrome.tabs.query({ active: true }, (t) => r(ids(t)))), [3]);
});

test("other tabs are listed as not active, and Threadix itself is not listed", async () => {
  const { chrome } = run({ popup: true, url: "https://bank.example/login" });
  assert.deepEqual(ids(await chrome.tabs.query({})), [3, 4]);
  assert.deepEqual(ids(await chrome.tabs.query({ active: false })), [4]);
  assert.deepEqual(ids(await chrome.tabs.query({ active: true, url: "https://news.example" })), []);
  assert.deepEqual(ids(await chrome.tabs.query({ currentWindow: false })), []);
});

test("with no page to act on it is a tab nothing can be done to, never another site", async () => {
  const { chrome } = run({ popup: true, url: null });
  const [t, ...more] = await chrome.tabs.query({ active: true, currentWindow: true });
  assert.equal(more.length, 0);
  assert.equal(t.id, -1);
  assert.equal(t.url, "chrome://newtab/");
});

test("a page that moved on is still that tab, and two of one site are not guessed between", async () => {
  const one = run({ popup: true, url: "https://bank.example/other" });
  assert.deepEqual(ids(await one.chrome.tabs.query({ active: true })), [3]);
  one.tabs = TABS;
  const two = run({ popup: true, url: "https://bank.example/other" }, [...TABS, tab(6, "https://bank.example/b")]);
  assert.deepEqual(ids(await two.chrome.tabs.query({ active: true })), [-1]);
  const live = TABS.map((t) => ({ ...t }));
  const moved = run({ popup: true, url: "https://bank.example/login" }, live);
  await moved.chrome.tabs.query({ active: true });
  live[2].url = "https://elsewhere.example/";
  assert.deepEqual(ids(await moved.chrome.tabs.query({ active: true })), [3]);
});

test("the same address twice: the one used last", async () => {
  const twice = [tab(3, "https://a.example/", { lastAccessed: 5 }), tab(4, "https://a.example/", { lastAccessed: 9 })];
  assert.deepEqual(ids(await run({ popup: true, url: "https://a.example/" }, twice).chrome.tabs.query({ active: true })), [4]);
});

test("links, windows and settings open; other kinds of address do not", async () => {
  const { chrome, opened } = run({ popup: true, url: null });
  await chrome.tabs.create({ url: "https://x.example/" });
  await chrome.tabs.create({ url: "full.html" });
  await chrome.windows.create({ url: "popup.html?uilocation=popout" });
  await chrome.runtime.openOptionsPage();
  await chrome.tabs.create({ url: "file:///c:/x" });
  await chrome.tabs.create({ url: "chrome-extension://other/x.html" });
  await chrome.tabs.create({});
  assert.deepEqual(opened, ["https://x.example/", "chrome-extension://abc/full.html", "chrome-extension://abc/popup.html?uilocation=popout", "chrome-extension://abc/o.html"]);
});

test("closing itself goes through Threadix; a settings window is left to answer for itself", async () => {
  const { win, location } = run({ popup: true, url: null });
  win.close();
  assert.equal(location.href, "https://threadix.invalid/close");
  assert.equal((await run({ popup: false, url: null }).chrome.tabs.query({})).length, TABS.length);
});

test("an extension without tab functions still starts", () => {
  const ctx = vm.createContext({ chrome: {}, location: { href: ME }, window: {}, URL, Set, Promise });
  vm.runInContext(`(${SRC.trim()})({"popup":true,"url":null})`, ctx);
});

test("the background part is given the page shown last, never Threadix or an extension's own page", async () => {
  const list = [tab(1, "http://tauri.localhost/", { lastAccessed: 99 }), tab(3, "https://a.example/", { lastAccessed: 5 }), tab(4, "https://b.example/", { lastAccessed: 9 }), tab(5, ME, { lastAccessed: 50 })];
  const location = { href: "chrome-extension://abc/sw.js" };
  const create = () => {};
  const chrome = { tabs: { create, query: async () => list }, runtime: {} };
  const ctx = vm.createContext({ chrome, location, URL, Set, Promise }); // a worker has no window
  vm.runInContext(`(${SRC.trim()})({ background: true })`, ctx);
  assert.deepEqual(ids(await chrome.tabs.query({ active: true, currentWindow: true })), [4]);
  assert.equal(chrome.tabs.create, create);
  list.splice(1, 2);
  assert.deepEqual(ids(await chrome.tabs.query({ active: true })), [-1]);
});
