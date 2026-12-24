import { call, callHooks } from "../lib/tauri";
import { isPrivate } from "../lib/private";
import { useOverlay } from "./overlay";
import { hostOf } from "../lib/url";
import { useSettings } from "./settings";
import { useApp } from "./store";

type Level = "error" | "warn" | "perf";

/** Commands that fail or take long as a matter of course, or that are the monitor itself. */
const QUIET = /^(?:monitor_|view_focus$|ui_focus$)/;
const recent = new Map<string, number>();
let windowStart = 0;
let windowCount = 0;

/** What the app was doing, so a problem can be placed. Private tabs are left out unless allowed. */
function context() {
  const s = useSettings.getState();
  const a = useApp.getState();
  const tab = a.tabs.find((t) => t.id === a.activeId);
  // plain files on disk: never a private tab's address, and only the site for any other
  const site = tab && !isPrivate(tab.id) ? hostOf(tab.url) : undefined;
  return {
    tab: tab ? { kind: tab.kind, private: isPrivate(tab.id), ...(site ? { site } : {}) } : null,
    tabs: a.tabs.length,
    overlay: useOverlay.getState().open,
    focused: document.hasFocus(),
    online: navigator.onLine,
    theme: s.theme,
  };
}

export function logEvent(level: Level, kind: string, message: string, detail: Record<string, unknown> = {}) {
  if (!useSettings.getState().monitorOn) return;
  const now = Date.now();
  if (now - windowStart > 10_000) [windowStart, windowCount] = [now, 0];
  if (++windowCount > 40) {
    if (windowCount === 41) void call("monitor_log", { level: "warn", kind: "log-flood", message: "More than 40 events in 10 seconds: the rest were dropped", detail: {} });
    return;
  }
  const key = `${kind}|${message}`;
  if (now - (recent.get(key) ?? 0) < 5000) return; // the same thing again within 5 seconds
  recent.set(key, now);
  if (recent.size > 200) recent.clear();
  void call("monitor_log", { level, kind, message: message.slice(0, 4000), detail: { ...detail, context: context() } });
}

const show = (v: unknown): string => {
  if (v instanceof Error) return v.stack ?? v.message;
  if (typeof v === "string") return v;
  try {
    return JSON.stringify(v);
  } catch {
    return String(v);
  }
};

export function configureMonitor() {
  const s = useSettings.getState();
  void call("monitor_configure", { enabled: s.monitorOn, level: s.monitorLevel, capMb: s.monitorCapMb });
}

export function initMonitor() {
  window.addEventListener("error", (e) => logEvent("error", "js-error", e.message, { file: e.filename, line: e.lineno, col: e.colno, stack: e.error?.stack }));
  window.addEventListener("unhandledrejection", (e) => {
    const r = e.reason as { message?: string; stack?: string } | undefined;
    logEvent("error", "unhandled-rejection", String(r?.message ?? r), { stack: r?.stack });
  });
  for (const level of ["error", "warn"] as const) {
    const original = console[level].bind(console);
    console[level] = (...args: unknown[]) => {
      original(...args);
      logEvent(level, `console-${level}`, args.map(show).join(" "));
    };
  }
  callHooks.failed = (cmd, err, ms) => {
    if (!QUIET.test(cmd)) logEvent("error", "command-failed", `${cmd}: ${show(err)}`, { command: cmd, ms: Math.round(ms) });
  };
  callHooks.slow = (cmd, ms) => {
    if (!QUIET.test(cmd)) logEvent("perf", "slow-command", `${cmd} took ${Math.round(ms)} ms`, { command: cmd, ms: Math.round(ms) });
  };
  try {
    new PerformanceObserver((list) => {
      for (const e of list.getEntries()) if (e.duration >= 200) logEvent("perf", "long-task", `The interface stalled for ${Math.round(e.duration)} ms`, { ms: Math.round(e.duration) });
    }).observe({ entryTypes: ["longtask"] });
  } catch {
    /* not supported by this engine */
  }
  useSettings.subscribe((s, p) => {
    if (s.monitorOn !== p.monitorOn || s.monitorLevel !== p.monitorLevel || s.monitorCapMb !== p.monitorCapMb) configureMonitor();
  });
}
