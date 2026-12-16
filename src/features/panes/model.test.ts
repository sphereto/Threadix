import assert from "node:assert/strict";
import { test } from "node:test";
import type { Workspace } from "../../lib/ws-types.ts";
import type { Tab } from "../../types.ts";
import {
  activeIdOf, broadcastTargets, checkSessionAddress, defaultTitleFor, isBlankNewTab, isFreshWorkspace, kindFromWsUrl, mergeTabs, moveItem,
  openSessions, planLegacyImport, sameSite, wsUrlFor,
} from "./model.ts";

const ws = (over: Partial<Workspace> = {}): Workspace => ({
  tabs: [{ id: "t1", url: "threadix://newtab", title: "" }],
  activeTab: "t1",
  isolated: [],
  profiles: [{ id: "p", name: "Profile 1" }],
  activeProfile: "p",
  panes: [],
  weights: {},
  ...over,
});
const tab = (over: Partial<Tab>): Tab => ({ id: "x", kind: "web", url: "https://a.test/", title: "A", loading: false, canBack: false, canFwd: false, ...over });

test("workspace URLs map to page kinds", () => {
  assert.equal(kindFromWsUrl("threadix://newtab"), "newtab");
  assert.equal(kindFromWsUrl("threadix://settings"), "settings");
  assert.equal(kindFromWsUrl("threadix://downloads"), "downloads");
  assert.equal(kindFromWsUrl("threadix://history"), "history");
  assert.equal(kindFromWsUrl("threadix://something-new"), "newtab");
  assert.equal(kindFromWsUrl("https://example.com/a"), "web");
  assert.equal(kindFromWsUrl("http://localhost:3000"), "web");
});

test("kinds map back to workspace URLs, and a web tab without an address becomes a blank tab", () => {
  assert.equal(wsUrlFor("settings", ""), "threadix://settings");
  assert.equal(wsUrlFor("downloads", ""), "threadix://downloads");
  assert.equal(wsUrlFor("newtab", ""), "threadix://newtab");
  assert.equal(wsUrlFor("web", "https://a.test/"), "https://a.test/");
  assert.equal(wsUrlFor("web", ""), "threadix://newtab");
});

test("default titles", () => {
  assert.equal(defaultTitleFor("newtab", ""), "New Tab");
  assert.equal(defaultTitleFor("web", "https://www.example.com/x"), "example.com");
});

test("only a blank New Tab page counts as blank", () => {
  assert.equal(isBlankNewTab({ kind: "newtab" }), true);
  assert.equal(isBlankNewTab({ kind: "web" }), false);
  assert.equal(isBlankNewTab({ kind: "settings" }), false);
});

test("mergeTabs follows the backend's order and keeps what the interface knows about a tab", () => {
  const prev = [tab({ id: "a", title: "Live title", loading: true }), tab({ id: "gone" })];
  const w = ws({
    tabs: [
      { id: "b", url: "https://b.test/", title: "" },
      { id: "a", url: "https://stale.test/", title: "Stale" },
    ],
    activeTab: "a",
  });
  const out = mergeTabs(prev, w);
  assert.deepEqual(out.map((t) => t.id), ["b", "a"]);
  assert.equal(out[1].title, "Live title");
  assert.equal(out[1].url, "https://a.test/");
  assert.equal(out[1].loading, true);
  assert.equal(out[0].kind, "web");
  assert.equal(out[0].title, "b.test");
});

test("mergeTabs gives new internal tabs no address and a readable title", () => {
  const out = mergeTabs([], ws({ tabs: [{ id: "s", url: "threadix://settings", title: "" }] }));
  assert.equal(out[0].kind, "settings");
  assert.equal(out[0].url, "");
  assert.equal(out[0].title, "Settings");
});

test("activeIdOf falls back to the first tab", () => {
  const tabs = [tab({ id: "a" }), tab({ id: "b" })];
  assert.equal(activeIdOf(ws({ activeTab: "b" }), tabs), "b");
  assert.equal(activeIdOf(ws({ activeTab: "zzz" }), tabs), "a");
  assert.equal(activeIdOf(ws({ activeTab: null }), tabs), "a");
  assert.equal(activeIdOf(ws(), []), "");
});

test("openSessions keeps opening order and skips unknown ids", () => {
  const w = ws({
    isolated: [
      { id: "a", name: "A", url: "https://a.test/", color: null, profileId: "p" },
      { id: "b", name: "B", url: "https://b.test/", color: null, profileId: "p" },
    ],
    panes: ["b", "ghost", "a"],
  });
  assert.deepEqual(openSessions(w).map((s) => s.id), ["b", "a"]);
});

test("broadcast goes to every open pane that is not switched off", () => {
  assert.deepEqual(broadcastTargets(["a", "b", "c"], ["b"]), ["a", "c"]);
  assert.deepEqual(broadcastTargets(["a"], ["a"]), []);
  assert.deepEqual(broadcastTargets([], ["a"]), []);
  assert.deepEqual(broadcastTargets(["a", "b"], ["gone"]), ["a", "b"]);
});

test("moveItem matches the backend's move and does not mutate its input", () => {
  const list = [{ id: "a" }, { id: "b" }, { id: "c" }];
  assert.deepEqual(moveItem(list, "a", 2).map((x) => x.id), ["b", "c", "a"]);
  assert.deepEqual(moveItem(list, "c", 0).map((x) => x.id), ["c", "a", "b"]);
  assert.deepEqual(moveItem(list, "b", 99).map((x) => x.id), ["a", "c", "b"]);
  assert.deepEqual(moveItem(list, "b", -4).map((x) => x.id), ["b", "a", "c"]);
  assert.deepEqual(moveItem(list, "nope", 1).map((x) => x.id), ["a", "b", "c"]);
  assert.deepEqual(list.map((x) => x.id), ["a", "b", "c"]);
});

test("a session needs a real web address, not a search", () => {
  assert.deepEqual(checkSessionAddress("claude.ai", "duckduckgo"), { ok: true, url: "https://claude.ai/" });
  assert.deepEqual(checkSessionAddress("http://localhost:8080/x", "duckduckgo"), { ok: true, url: "http://localhost:8080/x" });
  for (const bad of ["", "   ", "best pasta recipe", "claude", "file:///c:/x", "javascript:alert(1)", "threadix://settings"]) {
    const r = checkSessionAddress(bad, "duckduckgo");
    assert.equal(r.ok, false, bad);
  }
});

test("sameSite ignores www and the path", () => {
  assert.equal(sameSite("https://www.claude.ai/new", "https://claude.ai/chat/1"), true);
  assert.equal(sameSite("https://claude.ai", "https://chatgpt.com"), false);
  assert.equal(sameSite("not a url", "also not"), false);
});

test("a fresh workspace is exactly one blank tab", () => {
  assert.equal(isFreshWorkspace(ws()), true);
  assert.equal(isFreshWorkspace(ws({ tabs: [{ id: "t1", url: "https://a.test/", title: "" }] })), false);
  assert.equal(isFreshWorkspace(ws({ isolated: [{ id: "i", name: "I", url: "https://i.test/", color: null, profileId: "p" }] })), false);
  assert.equal(isFreshWorkspace(ws({ tabs: [...ws().tabs, { id: "t2", url: "threadix://newtab", title: "" }] })), false);
});

test("legacy import brings over web tabs, the active one, and workstation providers", () => {
  const saved = {
    activeId: "p2",
    tabs: [
      { id: "n1", kind: "newtab", url: "" },
      { id: "p1", kind: "web", url: "https://board.test/p/12" },
      { id: "p2", kind: "web", url: "https://notes.test/design" },
      { id: "s", kind: "settings", url: "" },
      { id: "w", kind: "workstation", ws: { panes: [{ provider: "claude" }, { provider: "gemini" }] } },
      { id: "w2", kind: "workstation", ws: { panes: [{ provider: "claude" }, { provider: "grok" }] } },
    ],
  };
  assert.deepEqual(planLegacyImport(saved, ws()), {
    tabs: ["https://board.test/p/12", "https://notes.test/design"],
    active: 1,
    providers: ["claude", "gemini", "grok"],
  });
});

test("legacy import never runs on a workspace that is already in use, and skips junk", () => {
  const saved = { tabs: [{ id: "p", kind: "web", url: "https://a.test/" }] };
  assert.equal(planLegacyImport(saved, ws({ tabs: [{ id: "t", url: "https://x.test/", title: "" }] })), null);
  assert.equal(planLegacyImport(null, ws()), null);
  assert.equal(planLegacyImport({}, ws()), null);
  assert.equal(planLegacyImport({ tabs: [] }, ws()), null);
  assert.equal(planLegacyImport({ tabs: [{ kind: "web", url: "javascript:alert(1)" }, null as never, { kind: "web", url: "file:///c:/x" }] }, ws()), null);
});

test("legacy import can leave tabs out (start on a new tab) but still bring chips", () => {
  const saved = { tabs: [{ id: "p", kind: "web", url: "https://a.test/" }, { id: "w", kind: "workstation", ws: { panes: [{ provider: "claude" }] } }] };
  assert.deepEqual(planLegacyImport(saved, ws(), { tabs: false }), { tabs: [], active: -1, providers: ["claude"] });
});
