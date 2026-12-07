import { useEffect, useLayoutEffect, useMemo, useRef } from "react";
import { call } from "../lib/tauri";
import { ENGINES, displayUrl, hostOf, internalUrlFor, resolveInput } from "../lib/url";
import { useApp } from "../state/store";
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
  run(newTab: boolean): void;
}

const COMMANDS: { words: string[]; title: string; icon: IconName; run: () => void }[] = [
  { words: ["settings", "preferences", "options"], title: "Open Settings", icon: "gear", run: () => useApp.getState().openInternal("settings") },
  { words: ["downloads", "download"], title: "Open Downloads", icon: "download", run: () => useApp.getState().openInternal("downloads") },
  { words: ["workstation", "ai", "panes", "compare", "split"], title: "Open AI workstation", icon: "split", run: () => useApp.getState().openWorkstation() },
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
    add({ id: "go", kind: "go", title: displayUrl(r.url), sub: "Go to address", tag: "Go", icon: "globe", run: (nt) => (nt ? s.openUrl(r.url, { newTab: true }) : s.navigate(s.activeId, r.url)) });
  } else if (r && r.type === "internal") {
    add({ id: "go", kind: "go", title: r.kind === "workstation" ? "AI workstation" : r.kind, sub: internalUrlFor(r.kind), tag: "Go", icon: "gear", run: () => s.navigate(s.activeId, q) });
  }
  add({
    id: "search",
    kind: "go",
    title: q,
    sub: `Search ${ENGINES[engine].name}`,
    tag: "Search",
    icon: "search",
    run: (nt) => {
      const url = ENGINES[engine].url.replace("%s", encodeURIComponent(q));
      nt ? s.openUrl(url, { newTab: true }) : s.navigate(s.activeId, url);
    },
  });

  for (const c of COMMANDS) {
    if (c.words.some((w) => w.startsWith(lq) && lq.length >= 2) || c.title.toLowerCase().includes(lq)) {
      add({ id: "cmd:" + c.title, kind: "command", title: c.title, tag: "Action", icon: c.icon, run: c.run });
    }
  }
  for (const t of s.tabs) {
    if (t.id === s.activeId) continue;
    if (t.title.toLowerCase().includes(lq) || t.url.toLowerCase().includes(lq)) {
      add({ id: "tab:" + t.id, kind: "tab", title: t.title, sub: t.url ? displayUrl(t.url) : internalUrlFor(t.kind), tag: "Switch to tab", run: () => s.activate(t.id) });
    }
  }
  for (const b of s.bookmarks) {
    if (b.title.toLowerCase().includes(lq) || b.url.toLowerCase().includes(lq)) {
      add({ id: "url:" + b.url, kind: "bookmark", title: b.title, sub: displayUrl(b.url), tag: "Bookmark", icon: "star", run: (nt) => (nt ? s.openUrl(b.url, { newTab: true }) : s.navigate(s.activeId, b.url)) });
    }
  }
  let hist = 0;
  for (const h of s.history) {
    if (hist >= 5) break;
    if (h.title.toLowerCase().includes(lq) || h.url.toLowerCase().includes(lq)) {
      hist++;
      add({ id: "url:" + h.url, kind: "history", title: h.title || hostOf(h.url), sub: displayUrl(h.url), tag: "History", run: (nt) => (nt ? s.openUrl(h.url, { newTab: true }) : s.navigate(s.activeId, h.url)) });
    }
  }
  return out;
}

function fullValue(tab: ReturnType<typeof useApp.getState>["tabs"][number]): string {
  if (tab.kind === "web") return tab.url;
  if (tab.kind === "newtab") return "";
  return internalUrlFor(tab.kind);
}

export function Omnibox() {
  const tab = useApp((s) => s.tabs.find((t) => t.id === s.activeId) ?? s.tabs[0]);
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
  const items = useMemo(() => (open ? buildSuggestions(omni.value) : []), [open, omni.value, history, bookmarks, tabs, engine]);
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

  const shown = omni.focused ? omni.value : tab.kind === "web" ? displayUrl(tab.url) : tab.kind === "newtab" ? "" : internalUrlFor(tab.kind);
  const secure = !omni.focused && tab.kind === "web" && tab.url.startsWith("https://");

  const commit = (newTab: boolean) => {
    const s = useApp.getState();
    const pick = items[omni.sel];
    if (pick) pick.run(newTab);
    else if (omni.value.trim()) {
      if (newTab) {
        const r = resolveInput(omni.value, engine);
        if (r?.type === "url" || r?.type === "search") s.openUrl(r.url, { newTab: true });
      } else s.navigate(s.activeId, omni.value);
    }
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
      if (omni.dirty) setOmni({ value: fullValue(tab), dirty: false, sel: 0 });
      else {
        inputRef.current?.blur();
        useApp.setState((s) => ({ pageFocusNonce: s.pageFocusNonce + 1 }));
      }
    }
  };

  const nav = tab.kind === "web";
  return (
    <div className={`pill${omni.focused ? " focus" : ""}`} role="search">
      <Icon name={secure ? "lock" : "search"} className={`i${secure ? " secure" : ""}`} />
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
        onFocus={() => setOmni({ focused: true, value: fullValue(tab), dirty: false, sel: 0 })}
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
                it.run(e.ctrlKey || e.metaKey);
                setOmni({ focused: false, dirty: false, value: "" });
                inputRef.current?.blur();
              }}
            >
              <span className="gi">{it.icon ? <Icon name={it.icon} /> : <Favicon />}</span>
              <span className="t">
                <b>{it.title}</b>
                {it.sub && <small>{it.sub}</small>}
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
      <button className="ib" title={tab.loading ? "Stop" : "Reload (Ctrl+R)"} aria-label={tab.loading ? "Stop loading" : "Reload"} disabled={!nav} onClick={reload}>
        <Icon name={tab.loading ? "close" : "reload"} />
      </button>
    </>
  );
}
