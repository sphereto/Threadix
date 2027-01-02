import { record } from "../lib/timing";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { inlineCompletion, matchHistory, hasWords, maySuggest, scopeOf, SCOPES, type Completion, type Scope } from "../lib/omnibox";
import { isPrivate } from "../lib/private";
import { call } from "../lib/tauri";
import { ENGINES, displayUrl, hostOf, internalUrlFor, resolveInput, sameOrigin, searchUrl } from "../lib/url";
import { inSessions, useApp } from "../state/store";
import { hasView, tabLabel } from "../state/native";
import { usePageShot } from "../state/pageshot";
import { useSettings } from "../state/settings";
import { Favicon } from "./Favicon";
import { Icon, type IconName } from "./Icon";
import { PAGES } from "../lib/pages";

interface Suggestion {
  id: string;
  kind: "go" | "suggest" | "tab" | "bookmark" | "history" | "command" | "scope";
  title: string;
  sub?: string;
  tag: string;
  icon?: IconName;
  /** what the box shows while this row is chosen with the arrow keys */
  fill: string;
  /** `here`: use the current tab instead of opening a new one */
  run(here: boolean): void;
}

const COMMANDS: { words: string[]; title: string; icon: IconName; run: () => void }[] = [
  { words: ["settings", "preferences", "options"], title: "Open Settings", icon: "gear", run: () => useApp.getState().openInternal("settings") },
  { words: ["downloads", "download"], title: "Open Downloads", icon: "download", run: () => useApp.getState().openInternal("downloads") },
  { words: ["history", "visited"], title: "Open History", icon: "history", run: () => useApp.getState().openInternal("history") },
  { words: ["extensions", "addons", "adblock", "plugins"], title: "Open Extensions", icon: "puzzle", run: () => useApp.getState().openInternal("extensions") },
  { words: ["overview", "pages", "threadix"], title: "Open Overview", icon: "grid", run: () => useApp.getState().openInternal("overview") },
  { words: ["workstation", "ai", "panes", "compare", "split", "sessions"], title: "Open AI panes", icon: "split", run: () => void useApp.getState().openWorkstation() },
  { words: ["theme", "dark", "light", "oled", "appearance", "accent"], title: "Appearance settings", icon: "gear", run: () => useApp.getState().openInternal("settings", "appearance") },
  { words: ["privacy", "trackers", "cookies", "security"], title: "Privacy settings", icon: "lock", run: () => useApp.getState().openInternal("settings", "privacy") },
  { words: ["shortcuts", "keyboard", "keys"], title: "Keyboard shortcuts", icon: "gear", run: () => useApp.getState().openInternal("settings", "shortcuts") },
];

/** "@history invoice": rows from one place only, as many as fit. */
function scoped(scope: Scope, words: string[], typed: string): Suggestion[] {
  const s = useApp.getState();
  const fits = (title: string, url: string) => hasWords(`${title} ${url}`, words);
  const page = (x: { url: string; title: string }, kind: "bookmark" | "history", tag: string): Suggestion => ({
    id: `url:${x.url}`, kind, title: x.title || hostOf(x.url), sub: displayUrl(x.url), fill: x.url, tag, icon: kind === "bookmark" ? "star" : undefined, run: (here) => s.go(x.url, here),
  });
  const rows =
    scope === "tabs"
      ? s.tabs
          .filter((t) => fits(t.title, t.url))
          .map((t): Suggestion => ({ id: "tab:" + t.id, kind: "tab", title: t.title, sub: t.url ? displayUrl(t.url) : internalUrlFor(t.kind), fill: t.url || internalUrlFor(t.kind), tag: "Switch to tab", run: () => s.activate(t.id) }))
      : scope === "bookmarks"
        ? s.bookmarks.filter((b) => fits(`${b.title} ${b.folder ?? ""}`, b.url)).map((b) => page(b, "bookmark", b.folder ?? "Bookmark"))
        : [...s.history].sort((a, b) => b.ts - a.ts).filter((h) => fits(h.title, h.url)).map((h) => page(h, "history", "History"));
  if (rows.length) return rows.slice(0, 12);
  return [{ id: "none", kind: "scope", title: words.length ? `Nothing in your ${scope} matches` : `Your ${scope} list is empty`, fill: typed, tag: "", icon: "search", run: () => {} }];
}

export function buildSuggestions(raw: string, completion: Completion | null = null, remote: string[] = []): Suggestion[] {
  const q = raw.trim();
  if (!q) return [];
  const only = scopeOf(raw);
  if (only) return scoped(only.scope, only.words, raw);
  if (q === "@" || /^@[a-z]+$/i.test(q)) {
    const some = SCOPES.filter((x) => x.scope.startsWith(q.slice(1).toLowerCase()));
    if (some.length) return some.map((x) => ({ id: "scope:" + x.scope, kind: "scope", title: "@" + x.scope, sub: x.hint, fill: `@${x.scope} `, tag: "", icon: "search", run: () => {} }));
  }
  const s = useApp.getState();
  const engine = useSettings.getState().searchEngine;
  const lq = q.toLowerCase();
  const out: Suggestion[] = [];
  const seen = new Set<string>();
  const add = (x: Suggestion) => {
    if (!seen.has(x.id)) {
      seen.add(x.id);
      out.push(x);
    }
  };
  const search = (text: string, id: string, kind: "go" | "suggest") => {
    const url = searchUrl(text, engine);
    add({ id, kind, title: text, fill: text, sub: kind === "go" ? `${ENGINES[engine].name} search` : undefined, tag: kind === "go" ? "Search" : "", icon: "search", run: (here) => s.go(url, here) });
  };

  // The first row is what Enter does.
  const r = resolveInput(q, engine);
  if (!r) return []; // a file or a script: nowhere to go, and nothing to send out
  if (completion) {
    add({ id: "url:" + completion.url, kind: "go", title: completion.title || displayUrl(completion.url), sub: displayUrl(completion.url), fill: completion.text, tag: "Go", icon: "globe", run: (here) => s.go(completion.url, here) });
    if (r?.type === "search") search(q, "search", "go");
  } else if (r?.type === "url") {
    add({ id: "url:" + r.url, kind: "go", title: displayUrl(r.url), fill: raw, tag: "Go", icon: "globe", run: (here) => s.go(r.url, here) });
  } else if (r?.type === "internal") {
    add({ id: "go", kind: "go", title: r.kind === "web" ? "" : PAGES[r.kind].title, sub: internalUrlFor(r.kind), fill: raw, tag: "Go", icon: r.kind === "web" ? "globe" : PAGES[r.kind].icon, run: () => s.openAddress(q) });
  } else {
    search(q, "search", "go");
  }

  for (const text of remote.filter((x) => x.toLowerCase() !== lq).slice(0, 6)) search(text, "suggest:" + text, "suggest");

  const open = s.tabs.filter((t) => !(t.id === s.activeId && !inSessions(s)) && (t.title.toLowerCase().includes(lq) || t.url.toLowerCase().includes(lq)));
  for (const t of open.slice(0, 2)) {
    add({ id: "tab:" + t.id, kind: "tab", title: t.title, sub: t.url ? displayUrl(t.url) : internalUrlFor(t.kind), fill: t.url || internalUrlFor(t.kind), tag: "Switch to tab", run: () => s.activate(t.id) });
  }
  let local = 0;
  for (const b of s.bookmarks) {
    if (local >= 2) break;
    if ((b.title.toLowerCase().includes(lq) || b.url.toLowerCase().includes(lq)) && !seen.has("url:" + b.url)) {
      local++;
      add({ id: "url:" + b.url, kind: "bookmark", title: b.title, sub: displayUrl(b.url), fill: b.url, tag: "Bookmark", icon: "star", run: (here) => s.go(b.url, here) });
    }
  }
  for (const h of matchHistory(q, s.history, 8)) {
    if (local >= 4) break;
    if (seen.has("url:" + h.url)) continue;
    local++;
    add({ id: "url:" + h.url, kind: "history", title: h.title || hostOf(h.url), sub: displayUrl(h.url), fill: h.url, tag: "History", run: (here) => s.go(h.url, here) });
  }
  for (const c of COMMANDS) {
    if (c.words.some((w) => w.startsWith(lq) && lq.length >= 3)) {
      add({ id: "cmd:" + c.title, kind: "command", title: c.title, fill: raw, tag: "Action", icon: c.icon, run: c.run });
      break;
    }
  }
  return out.slice(0, 12);
}

const remoteCache = new Map<string, string[]>();

/** Suggestions from Google for what is being typed. `null` turns them off. */
function useRemoteSuggestions(query: string | null): string[] {
  const [got, setGot] = useState<{ q: string; list: string[] }>({ q: "", list: [] });
  useEffect(() => {
    if (query === null) return;
    const cached = remoteCache.get(query);
    if (cached) return setGot({ q: query, list: cached });
    let live = true;
    const timer = setTimeout(() => {
      call<string[]>("search_suggest", { query })
        .then((list) => {
          if (!list?.length) return;
          if (remoteCache.size > 200) remoteCache.clear();
          remoteCache.set(query, list);
          if (live) setGot({ q: query, list });
        })
        .catch(() => {});
    }, 80);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [query]);
  if (query === null) return [];
  if (got.q === query) return got.list;
  // until the new answer arrives, keep the old rows that still fit, so the list does not jump
  return got.list.filter((x) => x.toLowerCase().startsWith(query.toLowerCase()));
}

function fullValue(tab: ReturnType<typeof useApp.getState>["tabs"][number]): string {
  if (tab.kind === "web") return tab.url;
  if (tab.kind === "newtab") return "";
  return internalUrlFor(tab.kind);
}

/** As in Chrome, the part of a search suggestion you have not typed yet is bold. */
function Rest({ text, q }: { text: string; q: string }) {
  const typed = q.trimStart();
  if (!text.toLowerCase().startsWith(typed.toLowerCase())) return <>{text}</>;
  return (
    <>
      {text.slice(0, typed.length)}
      <span className="m">{text.slice(typed.length)}</span>
    </>
  );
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
  const place = away ? "sessions" : tab.id;
  const draft = useApp((s) => s.drafts[place]);
  const setTyped = useApp((s) => s.setTyped);
  const setOmni = useApp((s) => s.setOmni);
  const setBlocker = useApp((s) => s.setBlocker);
  const history = useApp((s) => s.history);
  const bookmarks = useApp((s) => s.bookmarks);
  const tabs = useApp((s) => s.tabs);
  const engine = useSettings((s) => s.searchEngine);
  const suggestOn = useSettings((s) => s.searchSuggestions);
  const inputRef = useRef<HTMLInputElement>(null);
  // no inline completion right after deleting, or it would come straight back
  const [deleting, setDeleting] = useState(false);

  const open = omni.focused && omni.dirty && omni.value.trim().length > 0;
  const completion = useMemo(() => (open && !deleting ? inlineCompletion(omni.value, history, bookmarks) : null), [open, deleting, omni.value, history, bookmarks]);
  const remote = useRemoteSuggestions(open && suggestOn && !isPrivate(tab.id) && maySuggest(omni.value, engine) ? omni.value.trimStart() : null);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const items = useMemo(() => {
    if (!open) return [];
    const start = performance.now();
    const list = buildSuggestions(omni.value, completion, remote);
    queueMicrotask(() => record("Address suggestions", performance.now() - start)); // not during drawing
    return list;
  }, [open, omni.value, completion, remote.join("\n"), history, bookmarks, tabs, engine]);
  const showPanel = open && items.length > 0;
  const wanted = scopeOf(omni.value)?.words.join(" ") ?? omni.value; // "@history" itself is not looked for

  // A native page would cover the dropdown, so it is hidden meanwhile and a picture of it shown instead.
  const shot = useRef<Promise<void>>(Promise.resolve());
  const takeShot = () => {
    const label = tabLabel(tab.id);
    shot.current = !away && tab.kind === "web" && hasView(label) ? usePageShot.getState().take(label) : Promise.resolve();
  };

  useEffect(() => {
    if (!showPanel) return;
    let live = true;
    void shot.current.then(() => live && setBlocker("omnibox", true));
    return () => {
      live = false;
      setBlocker("omnibox", false);
    };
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

  const picked = showPanel && omni.sel > 0 ? items[omni.sel] : undefined;

  // switching tabs can end editing while the box still holds the focus: let it go, so the next
  // click starts afresh
  useLayoutEffect(() => {
    if (!omni.focused && document.activeElement === inputRef.current) inputRef.current?.blur();
  }, [omni.focused]);
  /** When focus last arrived, to tell the click that brought it from a later one. */
  const focusedAt = useRef(-Infinity);

  // the completed part is selected, so the next letter types over it
  useLayoutEffect(() => {
    const el = inputRef.current;
    if (el && completion && !picked && document.activeElement === el) el.setSelectionRange(omni.value.length, completion.text.length);
  }, [completion, picked, omni.value]);

  // Select-all the moment focus lands. A layout effect runs synchronously after the commit — before the
  // next keystroke can be processed — whereas a requestAnimationFrame let fast typing race the selection
  // (first character typed, then selected, then overwritten by the second).
  useLayoutEffect(() => {
    if (omni.focused) inputRef.current?.select();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [omni.focused]);

  const typed = picked ? picked.fill : (completion?.text ?? omni.value);
  const shown = omni.focused ? typed : draft !== undefined ? draft : away ? "" : tab.kind === "web" ? displayUrl(tab.url) : tab.kind === "newtab" ? "" : internalUrlFor(tab.kind);
  // The lock speaks for the page you see. An address still on its way there has shown nothing yet.
  const arrived = sameOrigin(tab.url, tab.settledUrl);
  const showsPage = !omni.focused && draft === undefined && !away;
  const secure = showsPage && tab.kind === "web" && arrived && tab.url.startsWith("https://");

  const done = () => {
    setTyped(place);
    setOmni({ focused: false, dirty: false, value: "" });
    inputRef.current?.blur();
  };

  /** "@history" is the start of a search, not a place to go: it is put in the box to go on from. */
  const narrows = (it: Suggestion | undefined) => {
    if (it?.kind !== "scope") return false;
    setOmni({ value: it.fill, dirty: true, sel: 0 });
    return true;
  };

  /** Enter uses this tab; Ctrl+Enter (or Alt+Enter) opens a new one. */
  const commit = (newTab: boolean) => {
    const here = !newTab && !away;
    const pick = items[omni.sel];
    if (narrows(pick)) return;
    if (pick) pick.run(here);
    else if (omni.value.trim()) useApp.getState().openAddress(omni.value, here);
    done();
    if (here) useApp.setState((s) => ({ pageFocusNonce: s.pageFocusNonce + 1 }));
  };

  const onKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.nativeEvent.isComposing) return;
    const move = e.key === "ArrowDown" || (e.key === "Tab" && !e.shiftKey) ? 1 : e.key === "ArrowUp" || e.key === "Tab" ? -1 : 0;
    if (move && !e.ctrlKey && !e.altKey) {
      if (!showPanel) return;
      e.preventDefault();
      setOmni({ sel: (omni.sel + move + items.length) % items.length });
    } else if (e.key === "Enter") {
      e.preventDefault();
      commit(e.ctrlKey || e.metaKey || e.altKey);
    } else if ((e.key === "ArrowRight" || e.key === "End") && !e.shiftKey && (completion || picked)) {
      setOmni({ value: typed, sel: 0 });
      setTyped(place, typed); // accept what is shown and go on editing it
    } else if (e.key === "Delete" && e.shiftKey && picked?.kind === "history") {
      e.preventDefault();
      useApp.setState((s) => ({ history: s.history.filter((h) => h.url !== picked.fill) }));
      setOmni({ sel: 0 });
    } else if (e.key === "Escape") {
      e.preventDefault();
      if (picked) setOmni({ sel: 0 });
      else if (omni.dirty || draft !== undefined) {
        setTyped(place);
        setOmni({ value: away ? "" : fullValue(tab), dirty: false, sel: 0 });
        requestAnimationFrame(() => document.activeElement === inputRef.current && inputRef.current?.select()); // select() would take focus back
      } else {
        inputRef.current?.blur();
        useApp.setState((s) => ({ pageFocusNonce: s.pageFocusNonce + 1 }));
      }
    }
  };

  const nav = !away && tab.kind === "web";
  return (
    <div className={`pill${omni.focused ? " focus" : ""}`} role="search">
      <Icon name={secure ? "lock" : "search"} className={`i${secure ? " secure" : ""}`} />
      {showsPage && tab.kind === "web" && tab.url.startsWith("http://") && <span className="insecure">Not secure</span>}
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
        title="Enter uses this tab. Ctrl+Enter opens a new one."
        // The click that brings focus selects the whole address; the next one places the cursor.
        // Coming back from a web page, the focus event can arrive just before this press, so a
        // press right after it counts as the same click.
        onMouseDown={(e) => {
          const el = e.currentTarget;
          if (document.activeElement === el && performance.now() - focusedAt.current > 600) return;
          e.preventDefault(); // no cursor is placed, so the selection stays
          el.focus();
          el.select();
          focusedAt.current = -Infinity;
        }}
        onFocus={() => {
          focusedAt.current = performance.now();
          takeShot();
          setOmni({ focused: true, value: draft ?? (away ? "" : fullValue(tab)), dirty: false, sel: 0 });
        }}
        onBlur={() => {
          if (draft !== undefined && !draft.trim()) setTyped(place); // an emptied box shows the address again
          setOmni({ focused: false, dirty: false });
        }}
        onChange={(e) => {
          if (!showPanel) takeShot();
          setDeleting((e.nativeEvent as InputEvent).inputType?.startsWith("delete") ?? false);
          setOmni({ value: e.target.value, dirty: true, sel: 0 });
          setTyped(place, e.target.value);
        }}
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
              onMouseDown={(e) => e.button === 1 && e.preventDefault()}
              onClick={(e) => {
                if (narrows(it)) return;
                it.run(!(e.ctrlKey || e.metaKey || e.altKey) && !away);
                done();
              }}
              onAuxClick={(e) => {
                if (e.button !== 1 || narrows(it)) return;
                it.run(false);
                done();
              }}
            >
              <span className="gi">{it.icon ? <Icon name={it.icon} /> : <Favicon letter={it.title} />}</span>
              <span className="t">
                <b>{it.kind === "suggest" ? <Rest text={it.title} q={omni.value} /> : it.kind === "tab" || it.kind === "history" || it.kind === "bookmark" ? <Hl text={it.title} q={wanted} /> : it.title}</b>
                {it.sub && <small>{it.kind === "tab" || it.kind === "history" || it.kind === "bookmark" ? <Hl text={it.sub} q={wanted} /> : it.sub}</small>}
              </span>
              {it.tag && <span className="tag">{it.tag}</span>}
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
