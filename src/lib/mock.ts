/**
 * Browser-only stand-in for the Rust backend, so the UI can be developed with
 * `npm run dev` and tested headlessly. Never loaded inside the real app.
 * Add `?demo` to the URL to preload sample data that mirrors the design mockups.
 */
import { call, mockEmit, mockHandlers } from "./tauri";
import type { Isolated, Workspace, WsTab } from "./ws-types";
import { resolveInput } from "./url";
import type { EngineId } from "../types";

const H = mockHandlers();
// Browser tests set `__txCalls` before loading; they may also swap a handler to simulate a failure.
if ((window as any).__txCalls) Object.assign(window, { __txHandlers: H, __txEmit: mockEmit });
const demo = new URLSearchParams(location.search).has("demo");
const ls = (k: string) => localStorage.getItem("threadix:" + k);

const now = Date.now();
const DEMO_DL = [
  { id: "d1", name: "brand-guidelines.pdf", path: "/dl/brand-guidelines.pdf", url: "https://cdn.example.com/brand-guidelines.pdf", host: "cdn.example.com", state: "done", bytes: 4_404_019, total: 4_404_019, speed: 0, started: now - 2 * 60e3, finished: now - 2 * 60e3, error: null },
  { id: "d2", name: "dataset-export.zip", path: "/dl/dataset-export.zip", url: "https://cdn.example.com/dataset-export.zip", host: "cdn.example.com", state: "progress", bytes: 85_983_232, total: 134_217_728, speed: 3_250_000, started: now - 30e3, finished: null, error: null },
  { id: "d3", name: "hero-render.png", path: "/dl/hero-render.png", url: "https://cdn.example.com/hero-render.png", host: "cdn.example.com", state: "done", bytes: 1_887_436, total: 1_887_436, speed: 0, started: now - 3600e3, finished: now - 3600e3, error: null },
  { id: "d4", name: "meeting-notes.docx", path: "/dl/meeting-notes.docx", url: "https://files.example.com/meeting-notes.docx", host: "files.example.com", state: "done", bytes: 88_064, total: 88_064, speed: 0, started: now - 26 * 3600e3, finished: now - 26 * 3600e3, error: null },
  { id: "d5", name: "setup-1.4.2.exe", path: "/dl/setup-1.4.2.exe", url: "https://files.example.com/setup-1.4.2.exe", host: "files.example.com", state: "failed", bytes: 0, total: null, speed: 0, started: now - 27 * 3600e3, finished: now - 27 * 3600e3, error: "network interrupted" },
];

H.settings_get = () => {
  const saved = JSON.parse(ls("settings") ?? "{}");
  return demo ? { weather: { city: "Lisbon, Portugal", lat: 38.72, lon: -9.14, unit: "c" }, userName: "Alex", ...saved } : saved;
};
H.settings_patch = ({ patch }: any) => {
  const next = { ...JSON.parse(ls("settings") ?? "{}"), ...patch };
  localStorage.setItem("threadix:settings", JSON.stringify(next));
  queueMicrotask(() => mockEmit("settings://changed", { ...H.settings_get({}) as object, ...next }));
  return next;
};
H.kv_get = ({ key }: any) => {
  if (demo && key === "app") {
    const t = (id: string, title: string, url: string) => ({ id, kind: "web", url, title, loading: false, canBack: true, canFwd: false });
    return JSON.stringify({
      tabs: [{ id: "n1", kind: "newtab", url: "", title: "New Tab", loading: false, canBack: false, canFwd: false }, t("p1", "Project board", "https://board.example.com/p/12"), t("p2", "Design notes", "https://notes.example.com/design"), t("p3", "Weather", "https://weather.example.com")],
      activeId: "n1",
      history: [
        { url: "https://board.example.com/p/12", title: "Project board", ts: now - 2 * 60e3, visits: 4 },
        { url: "https://notes.example.com/design", title: "Design notes", ts: now - 40 * 60e3, visits: 2 },
        { url: "https://weather.example.com", title: "Weather", ts: now - 3 * 3600e3, visits: 1 },
      ],
      notices: new URLSearchParams(location.search).has("many") ? Array.from({ length: 140 }, (_, i) => ({ id: `m${i}`, title: `Notice ${i + 1}`, ts: now - i * 60e3, kind: "info" })) : [
        { id: "x1", title: "Downloaded brand-guidelines.pdf", ts: now - 5 * 60e3, kind: "download", href: "threadix://downloads" },
        { id: "x2", title: "Trackers blocked on 3 sites", ts: now - 40 * 60e3, kind: "info" },
      ],
      usage: Object.fromEntries([5, 4, 3, 2, 1, 0].map((d, i) => {
        const dt = new Date(); dt.setDate(dt.getDate() - d);
        const k = `${dt.getFullYear()}-${String(dt.getMonth() + 1).padStart(2, "0")}-${String(dt.getDate()).padStart(2, "0")}`;
        return [k, { online: [2.7, 4.2, 3.3, 5.1, 3.6, 3.2][i] * 3600, trackers: i === 5 ? 128 : 40 }];
      })),
    });
  }
  return ls("kv-" + key);
};
H.kv_set = ({ key, value }: any) => localStorage.setItem("threadix:kv-" + key, value);
H.downloads_list = () => (demo ? DEMO_DL : []);
H.download_control = () => null;
H.take_links = () => [];
H.power_keep_awake = () => null;
// ?ext lists two, so the page and the toolbar button can be tried in the browser
const EXT = {
  folder: "(installed app's data folder)/extensions",
  stray: null,
  waiting: false,
  items: new URLSearchParams(location.search).has("ext")
    ? [
        { name: "a".repeat(32), title: "Sample blocker", version: "2.1", description: "Stops ads and trackers.", icon: null, permissions: ["declarativeNetRequest", "storage"], sites: ["<all_urls>"], popup: true, options: true, fromStore: true, on: true, running: true, waiting: false },
        { name: "local", title: "My own tool", version: "0.1", description: "", icon: null, permissions: [], sites: ["https://example.com/*"], popup: false, options: false, fromStore: false, on: false, running: false, waiting: false },
      ]
    : ([] as any[]),
};
const extNow = () => {
  for (const x of EXT.items) x.waiting = x.on !== x.running;
  EXT.waiting = EXT.items.some((x) => x.waiting);
  return structuredClone(EXT);
};
H.extensions_info = extNow;
H.extension_add = () => { throw "Extensions can only be added on Windows"; };
H.extension_set = ({ name, on }: any) => (EXT.items.forEach((x) => x.name === name && (x.on = on)), extNow());
H.extension_remove = ({ name }: any) => ((EXT.items = EXT.items.filter((x) => x.name !== name)), extNow());
H.extension_open = () => null;
H.extensions_open_folder = () => null;
/** `?slow`: a page takes a while to open, as it does while extensions load. */
H.view_create = () => (new URLSearchParams(location.search).has("slow") ? new Promise((done) => setTimeout(done, 2500)) : undefined);
H.view_unsaved = () => new URLSearchParams(location.search).has("unsaved");
H.open_default_apps = () => null;
// The browser preview has no network or native pages: a few fixed suggestions, no picture.
H.search_suggest = ({ query }: any) => (String(query).startsWith("how to fix") ? [`${query}one if the screen is frozen`, `${query}one battery draining fast`] : []);
// with ?shots, a drawn stand-in so pictures of pages can be tried in the browser
H.view_snapshot = ({ label }: any) =>
  new URLSearchParams(location.search).has("shots")
    ? `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="960" height="600"><rect width="960" height="600" fill="#f4f4f6"/><text x="60" y="120" font-size="48">${label}</text></svg>`)}`
    : null;
// ?update: a newer version arrives when asked for
let update = { step: "idle", version: null as string | null, percent: 0, message: null as string | null, page: "https://github.com/Sphereto/Threadix/releases/latest", automatic: true, updated: false };
const setUpdate = (x: Partial<typeof update>) => mockEmit("update://state", (update = { ...update, ...x }));
H.update_status = () => update;
H.update_check = () => {
  if (update.step === "ready") return;
  setUpdate({ step: "checking" });
  setTimeout(() => setUpdate(new URLSearchParams(location.search).has("update") ? { step: "ready", version: "9.9.9" } : { step: "current" }), 50);
};
H.update_restart = () => null;
H.app_info = () => ({ version: "0.0.0", tauri: "2.13", os: "browser", arch: "preview" });
H.app_stats = () => ({ memoryBytes: 412 * 1048576, processes: 6 });
H.win_toggle_maximize = () => false;
H.win_is_maximized = () => false;

if (demo) {
  // canned forecast so screenshots match the mockup without network access
  const realFetch = window.fetch.bind(window);
  window.fetch = (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (url.includes("api.open-meteo.com"))
      return Promise.resolve(new Response(JSON.stringify({ current: { temperature_2m: 31, weather_code: 2 }, daily: { temperature_2m_max: [33], temperature_2m_min: [25] } })));
    return realFetch(input, init);
  };
}

// ---- Planned commands (docs/plan/CONTRACT.md). Each thread keeps its own block.

// workspace (T06). Browser-only stand-in for src-tauri/src/workspace.rs, so `npm run dev` and the UI
// tests keep working: the same rules, saved with kv_set. The real app never loads this file; its
// workspace is the backend's (encrypted, with a profile of its own for every isolated session).
{
  type IO = (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
  const NEWTAB = "threadix://newtab";
  const MAX = { tabs: 5000, profiles: 8, isolated: 12 /* per profile */, panes: 6 };
  const id = () => "t" + Math.random().toString(36).slice(2, 9); // never "p": that marks a private tab

  function localWorkspace(io: IO): Record<string, (args: any) => Promise<Workspace>> {
    let ws: Workspace | null = null;

    async function toUrl(input: string): Promise<string> {
      const s = (await io("settings_get")) as { searchEngine?: EngineId } | undefined;
      const r = resolveInput(input, s?.searchEngine ?? "duckduckgo");
      if (!r) return NEWTAB;
      return r.type === "internal" ? `threadix://${r.kind}` : r.url;
    }
    const webUrl = async (input: string) => {
      const url = await toUrl(input);
      if (!/^https?:\/\//i.test(url)) throw "An isolated session needs a web address";
      return url;
    };
    const newTab = (url = NEWTAB): WsTab => ({ id: id(), url, title: "" });

    /** Always at least one tab and one profile; every session is in a profile; open panes are from the shown one. */
    function tidy(w: Workspace) {
      if (!w.tabs.length) w.tabs.push(newTab());
      if (!w.profiles.length) w.profiles.push({ id: id(), name: "Profile 1" });
      const known = new Set(w.profiles.map((p) => p.id));
      if (!known.has(w.activeProfile)) w.activeProfile = w.profiles[0].id;
      for (const s of w.isolated) if (!known.has(s.profileId)) s.profileId = w.profiles[0].id;
      if (!w.tabs.some((t) => t.id === w.activeTab)) w.activeTab = w.tabs[0].id;
      w.panes = w.panes.filter((p) => w.isolated.some((s) => s.id === p && s.profileId === w.activeProfile)).slice(0, MAX.panes);
      w.weights = Object.fromEntries(
        Object.entries(w.weights).filter(([k, v]) => v > 0 && (k === "tab" || w.isolated.some((s) => s.id === k))),
      );
    }

    async function load(): Promise<Workspace> {
      if (ws) return ws;
      const raw = (await io("kv_get", { key: "workspace" })) as string | null | undefined;
      let saved: Partial<Workspace> = {};
      try {
        saved = raw ? JSON.parse(raw) : {};
      } catch {
        /* damaged: start fresh */
      }
      ws = { tabs: [], activeTab: null, isolated: [], profiles: [], activeProfile: "", panes: [], weights: {}, ...saved };
      tidy(ws);
      return ws;
    }

    const command = (change: (w: Workspace, a: any) => unknown) => async (args: any) => {
      const w = await load();
      await change(w, args ?? {});
      tidy(w);
      await io("kv_set", { key: "workspace", value: JSON.stringify(w) });
      return structuredClone(w);
    };
    const move = <T extends { id: string }>(list: T[], key: string, to: number) => {
      const i = list.findIndex((x) => x.id === key);
      if (i < 0) return;
      const [item] = list.splice(i, 1);
      list.splice(Math.max(0, Math.min(to, list.length)), 0, item);
    };

    return {
      ws_get: command(() => {}),
      tab_open: command(async (w, a) => {
        if (w.tabs.length >= MAX.tabs) throw "Too many tabs are open";
        const t = newTab(await toUrl(a.input ?? ""));
        if (a.private) t.id = "p" + t.id;
        const at = a.after ? w.tabs.findIndex((x) => x.id === a.after) : -1;
        w.tabs.splice(at < 0 ? w.tabs.length : at + 1, 0, t); // right after its opener, like the backend
        if (a.activate) {
          w.activeTab = t.id;
          w.panes = []; // showing a tab closes the sessions
        }
      }),
      tab_close: command((w, a) => {
        const i = w.tabs.findIndex((t) => t.id === a.id);
        if (i < 0) return;
        w.tabs.splice(i, 1);
        if (w.activeTab === a.id) w.activeTab = (w.tabs[i] ?? w.tabs[i - 1])?.id ?? null;
      }),
      tab_activate: command((w, a) => {
        w.activeTab = a.id;
        w.panes = [];
      }),
      tab_move: command((w, a) => move(w.tabs, a.id, a.to)),
      tab_update: command((w, a) => {
        const t = w.tabs.find((x) => x.id === a.id);
        if (t) Object.assign(t, a.url ? { url: a.url } : {}, a.title ? { title: a.title } : {});
      }),
      isolated_add: command(async (w, a) => {
        if (w.isolated.filter((s) => s.profileId === w.activeProfile).length >= MAX.isolated) throw "This profile is full (12 sessions)";
        const url = await webUrl(a.input);
        const s: Isolated = { id: id(), name: a.name?.trim() || new URL(url).hostname, url, color: a.color || null, profileId: w.activeProfile };
        w.isolated.push(s);
      }),
      isolated_edit: command(async (w, a) => {
        const s = w.isolated.find((x) => x.id === a.id);
        if (!s) return;
        const e = a.edit ?? {};
        if (e.url) s.url = await webUrl(e.url);
        if (e.name?.trim()) s.name = e.name.trim();
        if (e.color !== undefined) s.color = e.color || null;
      }),
      isolated_remove: command((w, a) => void (w.isolated = w.isolated.filter((s) => s.id !== a.id))),
      // `to` is the position among the sessions of the same profile, as shown on the toolbar
      isolated_move: command((w, a) => {
        const s = w.isolated.find((x) => x.id === a.id);
        if (!s) return;
        const group = w.isolated.filter((x) => x.profileId === s.profileId);
        move(group, a.id, a.to);
        let next = 0;
        w.isolated = w.isolated.map((x) => (x.profileId === s.profileId ? group[next++] : x));
      }),
      profile_add: command((w, a) => {
        if (w.profiles.length >= MAX.profiles) throw "At most 8 profiles";
        const p = { id: id(), name: a.name?.trim().slice(0, 40) || `Profile ${w.profiles.length + 1}` };
        w.profiles.push(p);
        w.activeProfile = p.id;
        w.panes = [];
      }),
      profile_rename: command((w, a) => {
        const p = w.profiles.find((x) => x.id === a.id);
        if (p && a.name?.trim()) p.name = a.name.trim().slice(0, 40);
      }),
      profile_remove: command((w, a) => {
        if (w.profiles.length < 2) throw "The last profile cannot be deleted";
        w.profiles = w.profiles.filter((p) => p.id !== a.id);
        w.isolated = w.isolated.filter((s) => s.profileId !== a.id);
      }),
      profile_switch: command((w, a) => {
        if (a.id === w.activeProfile || !w.profiles.some((p) => p.id === a.id)) return;
        w.activeProfile = a.id;
        w.panes = []; // a profile always starts with its sessions closed
      }),
      pane_toggle: command((w, a) => {
        if (w.panes.includes(a.id)) w.panes = w.panes.filter((p) => p !== a.id);
        else if (w.panes.length >= MAX.panes) throw "At most 6 panes can be open at once";
        else w.panes.push(a.id);
      }),
      pane_weights_set: command((w, a) => void (w.weights = { ...a.weights })),
    };
  }

  Object.assign(H, localWorkspace((c, a) => call(c, a)));
}

// security (T2). Mirrors src-tauri/src/security: a 6-digit PIN or a passphrase of 12+ characters,
// 5 free tries then 30 s, 1 min, 2 min ... (cap 1 h). The delay and the secret (as a hash) are kept
// across reloads. A reload is a restart: once a lock exists the mock comes up locked. With no lock
// yet it stays unlocked so the rest of the interface is easy to work on; add `?lock` to start like
// the real app does (locked until a lock is created). Fails like the backend gate: see the end of file.
const LOCK_KEY = "threadix:lock";
type LockRec = { hash: string; kind: "pin" | "passphrase"; failed: number; until: number };
const sec = {
  rec: JSON.parse(localStorage.getItem(LOCK_KEY) ?? "null") as LockRec | null,
  unlocked: false,
};
sec.unlocked = !sec.rec && !new URLSearchParams(location.search).has("lock");
const saveLock = () => localStorage.setItem(LOCK_KEY, JSON.stringify(sec.rec));
const sha = async (s: string) =>
  [...new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode("threadix-mock:" + s)))].map((b) => b.toString(16).padStart(2, "0")).join("");
const kindOf = (s: string) => (/^[0-9]{6}$/.test(s) ? "pin" : [...s].length >= 12 ? "passphrase" : null);
const waitSecs = () => (sec.rec && sec.rec.until > Date.now() ? Math.ceil((sec.rec.until - Date.now()) / 1000) : null);
const status = () => ({
  configured: !!sec.rec,
  protected: !!sec.rec,
  unlocked: sec.unlocked,
  kind: sec.rec?.kind ?? null,
  failedAttempts: sec.rec?.failed ?? 0,
  retryAfterSecs: waitSecs(),
});
const BAD_SECRET = "Use a 6-digit PIN or a passphrase of at least 12 characters";
/** Counts the try like Keystore::unlock does. Throws the same messages the backend sends. */
async function tryOnce(secret: string) {
  const r = sec.rec;
  if (!r) throw "No PIN or passphrase has been set up yet.";
  const w = waitSecs();
  if (w) throw `Too many attempts. Try again in ${w}s.`;
  if ((await sha(secret)) === r.hash) {
    r.failed = 0;
    r.until = 0;
    saveLock();
    return;
  }
  r.failed++;
  r.until = r.failed >= 5 ? Date.now() + Math.min(30 * 2 ** Math.min(r.failed - 5, 16), 3600) * 1000 : 0;
  saveLock();
  const left = Math.max(0, 5 - r.failed);
  throw left > 0 ? `Wrong PIN or passphrase. ${left} ${left === 1 ? "try" : "tries"} before a delay.` : "Wrong PIN or passphrase.";
}
H.security_status = status;
H.security_setup = async ({ secret }: any) => {
  if (sec.rec) throw "A PIN or passphrase is already set up.";
  const kind = kindOf(String(secret));
  if (!kind) throw BAD_SECRET;
  sec.rec = { hash: await sha(secret), kind, failed: 0, until: 0 };
  sec.unlocked = true;
  saveLock();
  return status();
};
H.security_unlock = async ({ secret }: any) => {
  if (!sec.unlocked) {
    await tryOnce(String(secret));
    sec.unlocked = true;
  }
  return status();
};
H.security_lock = () => {
  if (!sec.rec) throw "No PIN or passphrase has been set up yet.";
  sec.unlocked = false;
  mockEmit("security://locked", { reason: "user" });
};
H.security_change_secret = async ({ old, new: next }: any) => {
  if (!sec.unlocked) throw "locked";
  if (next === "") {
    if (!sec.rec) return;
    await tryOnce(String(old));
    sec.rec = null;
    localStorage.removeItem(LOCK_KEY);
    return;
  }
  if (!sec.rec) {
    const first = kindOf(String(next));
    if (!first) throw BAD_SECRET;
    sec.rec = { hash: await sha(next), kind: first, failed: 0, until: 0 };
    return saveLock();
  }
  const kind = kindOf(String(next));
  if (!kind) throw BAD_SECRET;
  await tryOnce(String(old));
  Object.assign(sec.rec!, { hash: await sha(next), kind });
  saveLock();
};

// resilience (T7)
H.diag_report = () => "Threadix preview: no diagnostics in a browser.";

// hardening (T8)
const siteChoices = new Map<string, "allow" | "deny">(); // "origin kind" -> choice, for the preview
H.permission_respond = () => undefined;
H.site_settings_get = () => [...siteChoices].map(([key, decision]) => {
  const [origin, kind] = key.split(" ");
  return { origin, kind, decision };
});
H.site_settings_set = ({ origin, kind, decision }: any) => {
  if (decision === "ask") siteChoices.delete(`${origin} ${kind}`);
  else siteChoices.set(`${origin} ${kind}`, decision);
};
H.site_settings_reset = ({ origin }: any = {}) => {
  for (const key of [...siteChoices.keys()]) if (!origin || key.startsWith(`${origin} `)) siteChoices.delete(key);
};

// site data (T10)
const siteRow = (origin: string, localItems: number, age: number) =>
  ({ origin, jar: "@shared", localItems, databases: 0, skipped: [] as string[], bytes: localItems * 120, cookies: 2, updatedAt: Date.now() - age });
let siteRows = [siteRow("https://example.com", 3, 60_000), siteRow("https://news.example.org", 1, 3 * 86_400_000)];
const SITE_RANGES: Record<string, number> = { hour: 3_600_000, day: 86_400_000, week: 7 * 86_400_000, all: Infinity };
H.site_data_list = () => siteRows.map((r) => ({ ...r }));
H.site_data_clear = (a: { origin?: string; range: string }) => {
  const span = SITE_RANGES[a.range];
  if (span === undefined) throw "unknown time range";
  siteRows = siteRows.filter((r) => (a.origin && r.origin !== a.origin) || Date.now() - r.updatedAt > span);
};

// ---- T02: keep this block LAST. While locked, the real backend fails every command except these
// with "locked"; wrap every handler defined above so the interface sees the same thing.
const openWhileLocked = (c: string) => c.startsWith("security_") || c.startsWith("win_") || ["app_ready", "app_info", "app_quit"].includes(c);
for (const [cmd, fn] of Object.entries(H)) {
  if (!openWhileLocked(cmd)) {
    H[cmd] = (args) => {
      if (!sec.unlocked) throw "locked";
      return fn(args);
    };
  }
}
