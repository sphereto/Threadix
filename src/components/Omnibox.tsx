import { record } from "../lib/timing";
import { useEffect, useLayoutEffect, useMemo, useRef } from "react";
import { call } from "../lib/tauri";
import { ENGINES, displayUrl, hostOf, internalUrlFor, resolveInput } from "../lib/url";
import { inSessions, useApp } from "../state/store";
import { useSettings } from "../state/settings";
import { Favicon } from "./Favicon";
import { Icon, type IconName } from "./Icon";

interface Suggestion {
  id: string;
  kind: "go" | "tab" | "bookmark" | "history" | "command";
  title: string;
  sub?: string;
  tag: string;
  icon?: IconName;
  /** `here`: use the current tab instead of opening a new one */
  run(here: boolean): void;
}

const COMMANDS: { words: string[]; title: string; icon: IconName; run: () => void }[] = [
  { words: ["settings", "preferences", "options"], title: "Open Settings", icon: "gear", run: () => useApp.getState().openInternal("settings") },
  { words: ["downloads", "download"], title: "Open Downloads", icon: "download", run: () => useApp.getState().openInternal("downloads") },
  { words: ["workstation", "ai", "panes", "compare", "split", "sessions"], title: "Open AI panes", icon: "split", run: () => void useApp.getState().openWorkstation() },
  { words: ["theme", "dark", "light", "oled", "appearance", "accent"], title: "Appearance settings", icon: "gear", run: () => useApp.getState().openInternal("settings", "appearance") },
  { words: ["privacy", "trackers", "cookies", "security"], title: "Privacy settings", icon: "lock", run: () => useApp.getState().openInternal("settings", "privacy") },
  { words: ["shortcuts", "keyboard", "keys"], title: "Keyboard shortcuts", icon: "gear", run: () => useApp.getState().openInternal("settings", "shortcuts") },
];

export function buildSuggestions(raw: string): Suggestion[] {
  const q = raw.trim();
  if (!q) return [];
  const s = useApp.getState();
  const engine = useSettings.getState().searchEngine;
  const lq = q.toLowerCase();
  const out: Suggestion[] = [];
  const seen = new Set<string>();
  const add = (x: Suggestion) => {
    if (out.length < 9 && !seen.has(x.id)) {
      seen.add(x.id);
      out.push(x);
    }
  };

  const r = resolveInput(q, engine);
  if (r && r.type === "url") {
    add({ id: "go", kind: "go", title: displayUrl(r.url), sub: "Open in a new tab", tag: "Go", icon: "globe", run: (here) => s.go(r.url, here) });
  } else if (r && r.type === "internal") {
    add({ id: "go", kind: "go", title: r.kind === "workstation" ? "AI panes" : r.kind, sub: internalUrlFor(r.kind), tag: "Go", icon: "gear", run: () => s.openAddress(q) });
  }
  add({
    id: "search",
    kind: "go",
    title: q,
    sub: `Search ${ENGINES[engine].name} in a new tab`,
    tag: "Search",
    icon: "search",
    run: (here) => s.go(ENGINES[engine].url.replace("%s", encodeURIComponent(q)), here),
  });

  for (const c of COMMANDS) {
    if (c.words.some((w) => w.startsWith(lq) && lq.length >= 2) || c.title.toLowerCase().includes(lq)) {
      add({ id: "cmd:" + c.title, kind: "command", title: c.title, tag: "Action", icon: c.icon, run: c.run });
    }
  }
  for (const t of s.tabs) {
    if (t.id === s.activeId && !inSessions(s)) continue;
    if (t.title.toLowerCase().includes(lq) || t.url.toLowerCase().includes(lq)) {
      add({ id: "tab:" + t.id, kind: "tab", title: t.title, sub: t.url ? displayUrl(t.url) : internalUrlFor(t.kind), tag: "Switch to tab", run: () => s.activate(t.id) });
    }
  }
  for (const b of s.bookmarks) {
    if (b.title.toLowerCase().includes(lq) || b.url.toLowerCase().includes(lq)) {
      add({ id: "url:" + b.url, kind: "bookmark", title: b.title, sub: displayUrl(b.url), tag: "Bookmark", icon: "star", run: (here) => s.go(b.url, here) });
    }
  }
  let hist = 0;
  for (const h of s.history) {
    if (hist >= 5) break;
    if (h.title.toLowerCase().includes(lq) || h.url.toLowerCase().includes(lq)) {
      hist++;
      add({ id: "url:" + h.url, kind: "history", title: h.title || hostOf(h.url), sub: displayUrl(h.url), tag: "History", run: (here) => s.go(h.url, here) });
    }
  }
  return out;
}

function fullValue(tab: ReturnType<typeof useApp.getState>["tabs"][number]): string {
  if (tab.kind === "web") return tab.url;
  if (tab.kind === "newtab") return "";
  return internalUrlFor(tab.kind);
}

/** Typed text stands out inside a suggestion, so you can see why it matched. */
function Hl({ text, q }: { text: string; q: string }) {
  const terms = q.trim().toLowerCase().split(/\s+/).filter(Boolean);
  if (!terms.length) return <>{text}</>;
  const re = new RegExp(`(${terms.map((t) => t.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("|")})`, "ig");
  return (
    <>
      {text.split(re).map((part, i) =>
        i % 2 ? (
          <span key={i} className="m">
            {part}
          </span>
        ) : (
          part
        ),
      )}
    </>
  );
}

export function Omnibox() {
  const tab = useApp((s) => s.tabs.find((t) => t.id === s.activeId) ?? s.tabs[0]);
  // while sessions are shown the tab is hidden: the bar is empty and ready for a new search
  const away = useApp(inSessions);
  const omni = useApp((s) => s.omni);
  const nonce = useApp((s) => s.omniNonce);
  const setOmni = useApp((s) => s.setOmni);
  const setBlocker = useApp((s) => s.setBlocker);
  const history = useApp((s) => s.history);
  const bookmarks = useApp((s) => s.bookmarks);
  const tabs = useApp((s) => s.tabs);
  const engine = useSettings((s) => s.searchEngine);
  const inputRef = useRef<HTMLInputElement>(null);

  const open = omni.focused && omni.dirty && omni.value.trim().length > 0;
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const items = useMemo(() => {
    if (!open) return [];
    const start = performance.now();
    const list = buildSuggestions(omni.value);
    queueMicrotask(() => record("Address suggestions", performance.now() - start)); // not during drawing
    return list;
  }, [open, omni.value, history, bookmarks, tabs, engine]);
  const showPanel = open && items.length > 0;

  useEffect(() => {
    setBlocker("omnibox", showPanel);
    return () => setBlocker("omnibox", false);
  }, [showPanel, setBlocker]);

  // focus requests (Ctrl+L, new tab …) — pull keyboard focus back from a native page first
  useEffect(() => {
    if (nonce === 0) return;
    let cancelled = false;
    void call("ui_focus").then(() => {
      if (cancelled) return;
      inputRef.current?.focus();
      inputRef.current?.select();
    });
    return () => {
      cancelled = true;
    };
  }, [nonce]);

  // Select-all the moment focus lands. A layout effect runs synchronously after the commit — before the
  // next keystroke can be processed — whereas a requestAnimationFrame let fast typing race the selection
  // (first character typed, then selected, then overwritten by the second).
  useLayoutEffect(() => {
    if (omni.focused) inputRef.current?.select();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [omni.focused]);

  const shown = omni.focused ? omni.value : away ? "" : tab.kind === "web" ? displayUrl(tab.url) : tab.kind === "newtab" ? "" : internalUrlFor(tab.kind);
  const secure = !omni.focused && !away && tab.kind === "web" && tab.url.startsWith("https://");

  /** Enter opens a new tab; Alt+Enter (or Ctrl+Enter) uses the current one. */
  const commit = (here: boolean) => {
    const pick = items[omni.sel];
    if (pick) pick.run(here);
    else if (omni.value.trim()) useApp.getState().openAddress(omni.value, here);
    setOmni({ focused: false, dirty: false, value: "" });
    inputRef.current?.blur();
  };

  const onKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      if (!items.length) return;
      e.preventDefault();
      const n = items.length;
      setOmni({ sel: (omni.sel + (e.key === "ArrowDown" ? 1 : -1) + n) % n });
    } else if (e.key === "Enter") {
      e.preventDefault();
      commit(e.ctrlKey || e.metaKey || e.altKey);
    } else if (e.key === "Escape") {
      e.preventDefault();
      if (omni.dirty) setOmni({ value: away ? "" : fullValue(tab), dirty: false, sel: 0 });
      else {
        inputRef.current?.blur();
        useApp.setState((s) => ({ pageFocusNonce: s.pageFocusNonce + 1 }));
      }
    }
  };

  const nav = !away && tab.kind === "web";
  return (
    <div className={`pill${omni.focused ? " focus" : ""}`} role="search">
      <Icon name={secure ? "lock" : "search"} className={`i${secure ? " secure" : ""}`} />
      {!omni.focused && !away && tab.kind === "web" && tab.url.startsWith("http://") && <span className="insecure">Not secure</span>}
      <input
        ref={inputRef}
        type="text"
        value={shown}
        spellCheck={false}
        autoComplete="off"
        autoCapitalize="off"
        aria-label="Search or enter address"
        aria-expanded={showPanel}
        aria-autocomplete="list"
        placeholder="Search or enter address"
        title="Enter opens a new tab. Alt+Enter uses this tab."
        onFocus={() => setOmni({ focused: true, value: away ? "" : fullValue(tab), dirty: false, sel: 0 })}
        onBlur={() => setOmni({ focused: false, dirty: false })}
        onChange={(e) => setOmni({ value: e.target.value, dirty: true, sel: 0 })}
        onKeyDown={onKeyDown}
      />
      <NavButtons nav={nav} tab={tab} />
      {showPanel && (
        <div className="sug" role="listbox" onMouseDown={(e) => e.preventDefault()}>
          {items.map((it, i) => (
            <div
              key={it.id}
              role="option"
              aria-selected={i === omni.sel}
              className={`sug-row${i === omni.sel ? " on" : ""}`}
              onMouseMove={() => i !== omni.sel && setOmni({ sel: i })}
              onClick={(e) => {
                useApp.getState().setOmni({ sel: i });
                it.run(e.ctrlKey || e.metaKey || e.altKey);
                setOmni({ focused: false, dirty: false, value: "" });
                inputRef.current?.blur();
              }}
            >
              <span className="gi">{it.icon ? <Icon name={it.icon} /> : <Favicon letter={it.title} />}</span>
              <span className="t">
                <b>{it.kind === "tab" || it.kind === "history" || it.kind === "bookmark" ? <Hl text={it.title} q={omni.value} /> : it.title}</b>
                {it.sub && <small>{it.kind === "tab" || it.kind === "history" || it.kind === "bookmark" ? <Hl text={it.sub} q={omni.value} /> : it.sub}</small>}
              </span>
              <span className="tag">{it.tag}</span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

function NavButtons({ nav, tab }: { nav: boolean; tab: ReturnType<typeof useApp.getState>["tabs"][number] }) {
  const goHistory = useApp((s) => s.goHistory);
  const reload = useApp((s) => s.reload);
  return (
    <>
      <button className="ib" title="Back (Alt+←)" aria-label="Back" disabled={!nav} style={nav && !tab.canBack ? { opacity: 0.4 } : undefined} onClick={() => goHistory(-1)}>
        <Icon name="back" />
      </button>
      <button className="ib" title="Forward (Alt+→)" aria-label="Forward" disabled={!nav} style={!nav || !tab.canFwd ? { opacity: 0.4 } : undefined} onClick={() => goHistory(1)}>
        <Icon name="forward" />
      </button>
      <button className="ib" title={nav && tab.loading ? "Stop" : "Reload (Ctrl+R)"} aria-label={nav && tab.loading ? "Stop loading" : "Reload"} disabled={!nav} onClick={reload}>
        <Icon name={nav && tab.loading ? "close" : "reload"} />
      </button>
    </>
  );
}
