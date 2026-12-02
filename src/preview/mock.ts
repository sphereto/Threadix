// Preview-only stand-in for the Rust backend, swapped in by `vite build --mode preview`.
// The real app never imports this file. Session pages are drawn as placeholder panels.
import type { Layout, Session } from "../lib/api";

type Handler = (e: { payload: unknown }) => void;
const listeners = new Map<string, Set<Handler>>();
const emit = (name: string, payload: unknown) => listeners.get(name)?.forEach((h) => h({ payload }));

export function listen(name: string, cb: Handler): Promise<() => void> {
  const set = listeners.get(name) ?? new Set<Handler>();
  set.add(cb);
  listeners.set(name, set);
  return Promise.resolve(() => void set.delete(cb));
}

const DEMO_PIN = "123456";
let secret = DEMO_PIN;
let configured = location.hash !== "#setup";
let unlocked = false;
let failed = 0;
let lockedUntil = 0;
let layout: Layout = "split2";
let idleUnload = 0;
let suspendAfter = 10;
let autoLock = 30;
let recordHistory = true;
let searchEngine = "duckduckgo";
let history = [
  { url: "https://claude.ai/chat/4f2", title: "Planning the release", last_visit: 1_764_000_000, visits: 4 },
  { url: "https://docs.rs/serde", title: "serde - Rust", last_visit: 1_763_900_000, visits: 2 },
  { url: "https://chatgpt.com", title: "ChatGPT", last_visit: 1_763_800_000, visits: 9 },
];
let sessions: Session[] = [
  { id: "s-demo-claude", title: "Claude", url: "https://claude.ai", isolation: "shared" },
  { id: "s-demo-chatgpt", title: "ChatGPT", url: "https://chatgpt.com", isolation: "shared" },
  { id: "s-demo-gemini", title: "Gemini (work account)", url: "https://gemini.google.com", isolation: "isolated" },
];

const fail = (code: string, message: string, extra: Record<string, unknown> = {}) => {
  throw { code, message, ...extra };
};
const ENGINES: Record<string, string> = {
  duckduckgo: "https://duckduckgo.com/?q=",
  google: "https://www.google.com/search?q=",
  bing: "https://www.bing.com/search?q=",
  brave: "https://search.brave.com/search?q=",
};
// Simplified version of the real rules in crates/storage/src/address.rs.
function resolveInput(raw: string): { kind: "navigate" | "search"; url: string } {
  const t = raw.trim();
  if (!t) fail("invalid_input", "Type an address or something to search for");
  if (/^https?:\/\/[^\s/]\S*$/i.test(t)) return { kind: "navigate", url: t.replace(/^https?:\/\//i, (m) => m.toLowerCase()) };
  if (/^(javascript|file|data|about|chrome|mailto):/i.test(t) && !/\s/.test(t)) fail("invalid_input", "Only web addresses (http and https) can be opened");
  if (/^(localhost|\d+\.\d+\.\d+\.\d+)(:\d+)?([/?#]\S*)?$/i.test(t)) return { kind: "navigate", url: `http://${t}` };
  if (!/\s/.test(t) && /^[a-z0-9-]+(\.[a-z0-9-]+)*\.[a-z]{2,}([:/?#]\S*)?$/i.test(t)) return { kind: "navigate", url: `https://${t}` };
  return { kind: "search", url: ENGINES[searchEngine] + encodeURIComponent(t).replace(/%20/g, "+") };
}
const kindOf = (s: string) => (/^\d{6}$/.test(s) ? "pin" : "passphrase");
const delay = (n: number) => (n < 5 ? 0 : Math.min(30 * 2 ** (n - 5), 3600));
const retry = () => Math.max(0, Math.ceil((lockedUntil - Date.now()) / 1000));
const needUnlocked = () => unlocked || fail("locked", "Threadix is locked");

// ---- placeholder panels standing in for the native session webviews
const panels = new Map<string, HTMLElement>();
const css = document.createElement("style");
css.textContent = `
.fake-page{position:fixed;z-index:5;display:flex;flex-direction:column;overflow:hidden;background:var(--surface);border:1px solid var(--border);border-radius:8px}
.fake-page .bar{padding:8px 12px;border-bottom:1px solid var(--border);color:var(--muted);font-size:12px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.fake-page .body{padding:18px;display:grid;gap:10px;align-content:start}
.fake-page h2{margin:0;font-size:16px}
.fake-page .sk{height:10px;border-radius:5px;background:var(--surface-2)}
.fake-page .note{color:var(--muted);font-size:12px}
.fake-page.loading .bar::after{content:" · loading…"}
.preview-pill{position:fixed;right:10px;bottom:10px;z-index:50;display:flex;gap:8px;align-items:center;padding:6px 10px;font-size:12px;color:var(--muted);background:var(--surface);border:1px solid var(--border);border-radius:999px}
.preview-pill button{padding:2px 8px;font-size:12px;border-radius:999px}
@media (max-width:700px){.toolbar{flex-wrap:wrap}.toast{max-width:120px}}`;
document.head.append(css);

function panelFor(s: Session): HTMLElement {
  let el = panels.get(s.id);
  if (!el) {
    el = document.createElement("div");
    el.className = "fake-page";
    const bar = Object.assign(document.createElement("div"), { className: "bar" });
    const body = Object.assign(document.createElement("div"), { className: "body" });
    const h = document.createElement("h2");
    const note = Object.assign(document.createElement("div"), { className: "note", textContent: "A real session webview fills this area." });
    body.append(h, note);
    for (const w of [92, 78, 85, 60]) {
      const sk = Object.assign(document.createElement("div"), { className: "sk" });
      sk.style.width = `${w}%`;
      body.append(sk);
    }
    el.append(bar, body);
    document.body.append(el);
    panels.set(s.id, el);
  }
  el.querySelector(".bar")!.textContent = s.url;
  el.querySelector("h2")!.textContent = s.title;
  return el;
}
const clearPanels = () => {
  panels.forEach((p) => p.remove());
  panels.clear();
};

const pill = document.createElement("div");
pill.className = "preview-pill";
pill.append(`Preview · sample data · PIN ${DEMO_PIN}`);
const simulate = Object.assign(document.createElement("button"), { textContent: "Simulate stuck page" });
simulate.onclick = () => {
  const id = [...panels].find(([, el]) => el.style.display !== "none")?.[0];
  if (id) emit("session-error", { id, reason: "timeout" });
};
pill.append(simulate);
const idleLock = Object.assign(document.createElement("button"), { textContent: "Simulate idle lock" });
idleLock.onclick = () => {
  unlocked = false;
  clearPanels();
  emit("auto-locked", { warning: null });
};
pill.append(idleLock);
for (const [label, hash] of [["First-run screen", "#setup"], ["Lock screen", ""]] as const) {
  const b = Object.assign(document.createElement("button"), { textContent: label });
  b.onclick = () => {
    location.hash = hash;
    location.reload();
  };
  pill.append(b);
}
document.body.append(pill);

export async function invoke<T>(cmd: string, args: Record<string, any> = {}): Promise<T> {
  const ok = (v: unknown = null) => v as T;
  switch (cmd) {
    case "security_status":
      return ok({
        configured,
        unlocked,
        kind: configured ? kindOf(secret) : null,
        failed_attempts: failed,
        retry_after_secs: retry() || null,
      });
    case "setup_secret": {
      const s = String(args.secret);
      if (!/^\d{6}$/.test(s) && [...s].length < 12) fail("invalid_input", "Use a 6-digit PIN or a passphrase of at least 12 characters");
      secret = s;
      configured = unlocked = true;
      return ok({ warning: null });
    }
    case "unlock": {
      if (retry() > 0) fail("locked_out", `Too many attempts, try again in ${retry()}s`, { retry_after_secs: retry() });
      if (args.secret === secret) {
        failed = 0;
        unlocked = true;
        return ok({ warning: null });
      }
      failed += 1;
      lockedUntil = delay(failed) ? Date.now() + delay(failed) * 1000 : 0;
      const left = Math.max(0, 5 - failed);
      fail("wrong_secret", `Wrong PIN or passphrase (${left} free attempts left)`, { attempts_left: left });
      break;
    }
    case "lock":
    case "lock_and_quit":
      unlocked = false;
      clearPanels();
      return ok({ warning: null });
    case "get_workspace":
      needUnlocked();
      return ok({ sessions, layout, portable: true });
    case "add_session": {
      needUnlocked();
      const url = resolveInput(String(args.input)).url;
      if (sessions.length >= 12) fail("invalid_input", "You can have at most 12 sessions");
      const s = {
        id: `s-${Math.random().toString(16).slice(2, 14)}`,
        title: String(args.title).trim() || new URL(url).host,
        url,
        isolation: args.isolated ? ("isolated" as const) : ("shared" as const),
      };
      sessions = [...sessions, s];
      return ok(s);
    }
    case "remove_session":
      sessions = sessions.filter((s) => s.id !== args.id);
      panels.get(args.id)?.remove();
      panels.delete(args.id);
      return ok();
    case "rename_session":
      sessions = sessions.map((s) => (s.id === args.id ? { ...s, title: String(args.title).trim() || s.title } : s));
      return ok();
    case "navigate": {
      const resolved = resolveInput(String(args.input));
      sessions = sessions.map((s) => (s.id === args.id ? { ...s, url: resolved.url } : s));
      emit("session-page", { id: args.id, url: resolved.url, loading: false });
      const s = sessions.find((x) => x.id === args.id);
      if (s) panelFor(s);
      return ok(resolved);
    }
    case "resolve_address":
      return ok(resolveInput(String(args.input)));
    case "set_search_engine":
      searchEngine = String(args.engine);
      return ok();
    case "session_nav": {
      const s = sessions.find((x) => x.id === args.id);
      if (args.action === "reload" && s) {
        const p = panelFor(s);
        p.classList.add("loading");
        setTimeout(() => p.classList.remove("loading"), 700);
      }
      return ok();
    }
    case "set_layout":
      layout = args.layout;
      return ok();
    case "set_frames": {
      needUnlocked();
      const shown = new Set<string>();
      for (const f of args.frames as { id: string; x: number; y: number; w: number; h: number }[]) {
        const s = sessions.find((x) => x.id === f.id);
        if (!s) continue;
        shown.add(f.id);
        const el = panelFor(s);
        Object.assign(el.style, { display: "flex", left: `${f.x}px`, top: `${f.y}px`, width: `${f.w}px`, height: `${f.h}px` });
      }
      panels.forEach((el, id) => !shown.has(id) && (el.style.display = "none"));
      return ok();
    }
    case "session_retry": {
      emit("session-page", { id: args.id, url: sessions.find((x) => x.id === args.id)?.url ?? "", loading: true });
      setTimeout(() => emit("session-page", { id: args.id, url: sessions.find((x) => x.id === args.id)?.url ?? "", loading: false }), 800);
      return ok();
    }
    case "focus_session":
    case "open_path":
      return ok();
    case "get_settings":
      needUnlocked();
      return ok({ idle_unload_minutes: idleUnload, suspend_after_minutes: suspendAfter, auto_lock_minutes: autoLock, record_history: recordHistory, search_engine: searchEngine });
    case "search_history": {
      const words = String(args.query).toLowerCase().split(/\s+/).filter(Boolean);
      return ok(history.filter((e) => words.every((w) => `${e.url} ${e.title}`.toLowerCase().includes(w))));
    }
    case "remove_history_entry":
      history = history.filter((e) => e.url !== args.url);
      return ok();
    case "clear_history":
      history = [];
      return ok();
    case "set_record_history":
      recordHistory = Boolean(args.on);
      return ok();
    case "set_auto_lock":
      autoLock = Number(args.minutes);
      return ok();
    case "move_session": {
      const from = sessions.findIndex((s) => s.id === args.id);
      if (from >= 0) {
        const next = [...sessions];
        const [item] = next.splice(from, 1);
        next.splice(Math.min(Number(args.to), next.length), 0, item!);
        sessions = next;
      }
      return ok();
    }
    case "set_suspend_after":
      suspendAfter = Number(args.minutes);
      return ok();
    case "set_idle_unload":
      idleUnload = Number(args.minutes);
      return ok();
    case "change_secret": {
      if (args.old !== secret) fail("wrong_secret", "Wrong PIN or passphrase (5 free attempts left)", { attempts_left: 5 });
      const n = String(args.new);
      if (!/^\d{6}$/.test(n) && [...n].length < 12) fail("invalid_input", "Use a 6-digit PIN or a passphrase of at least 12 characters");
      secret = n;
      return ok();
    }
    case "get_report":
      return ok("Threadix 0.1.0 (portable)\nWebView: preview\n\n--- recent log ---\n(sample data)\n");
    case "get_diagnostics":
      return ok({ version: "0.1.0", edition: "portable", data_dir: "E:\\Threadix\\ThreadixData", webview: "preview" });
  }
  return fail("internal", `Unknown command ${cmd}`);
}
