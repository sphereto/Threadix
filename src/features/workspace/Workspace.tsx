import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import {
  api,
  ApiError,
  onDownload,
  onFlags,
  onPage,
  onSessionError,
  onShortcut,
  onVaultStatus,
  type Frame,
  type Layout,
  type Nav,
  type Session,
  type ShortcutEvent,
} from "../../lib/api";
import { HistoryView } from "./HistoryView";
import { SettingsView } from "./SettingsView";
import { TabStrip } from "./TabStrip";
import { Toolbar } from "./Toolbar";
import { columnsFor, framesFor, visibleSessions, windowStart } from "./layout";
import { moveItem } from "./order";
import { shortcutFor, stepTab } from "./shortcuts";

interface Props {
  notice: string | null;
  onLocked: (warning: string | null) => void;
}

const toggle = (set: Set<string>, id: string, on: boolean) => {
  if (set.has(id) === on) return set;
  const next = new Set(set);
  if (on) next.add(id);
  else next.delete(id);
  return next;
};

export function Workspace({ notice, onLocked }: Props) {
  const [sessions, setSessions] = useState<Session[]>([]);
  const [layout, setLayout] = useState<Layout>("single");
  const [activeId, setActiveId] = useState<string | null>(null);
  const [start, setStart] = useState(0);
  const [urls, setUrls] = useState<Record<string, string>>({});
  const [loading, setLoading] = useState<Set<string>>(new Set());
  const [flags, setFlags] = useState<Record<string, { can_back: boolean; can_forward: boolean }>>({});
  const [errors, setErrors] = useState<Set<string>>(new Set());
  const [placed, setPlaced] = useState<Frame[]>([]); // frames relative to the content area
  const [view, setView] = useState<"sessions" | "settings" | "history">("sessions");
  const [newIsolated, setNewIsolated] = useState(false);
  const [adding, setAdding] = useState(false);
  const [focusTick, setFocusTick] = useState(0);
  const [saveOk, setSaveOk] = useState(true);
  const [error, setError] = useState(notice ?? "");
  const [download, setDownload] = useState<string | null>(null);
  const contentRef = useRef<HTMLElement>(null);

  const fail = (e: unknown) => setError(e instanceof ApiError ? e.message : String(e));
  const run = (p: Promise<unknown>) => p.catch(fail);

  const select = (id: string) => {
    setActiveId(id);
    setAdding(false);
    setView("sessions");
    setTimeout(() => void api.focusSession(id).catch(() => {}), 150); // after the page is shown
  };
  const doLock = () => run(api.lock().then((o) => onLocked(o.warning)));

  function runShortcut(s: ShortcutEvent) {
    switch (s.action) {
      case "new_tab":
        setView("sessions");
        setAdding(true);
        setFocusTick((t) => t + 1);
        break;
      case "focus_address":
        setView("sessions");
        setFocusTick((t) => t + 1);
        break;
      case "next_tab":
      case "prev_tab": {
        const id = stepTab(sessions.map((x) => x.id), activeId, s.action === "next_tab" ? 1 : -1);
        if (id) select(id);
        break;
      }
      case "select_tab": {
        const id = sessions[s.index]?.id;
        if (id) select(id);
        break;
      }
      case "lock":
        void doLock();
        break;
      case "history":
        setView((v) => (v === "history" ? "sessions" : "history"));
        break;
    }
  }
  // Event handlers below are registered once, so they call through a ref to see fresh state.
  const latest = useRef({ runShortcut, errors });
  latest.current = { runShortcut, errors };

  useEffect(() => {
    api.getWorkspace().then((w) => {
      setSessions(w.sessions);
      setLayout(w.layout);
      setActiveId(w.sessions[0]?.id ?? null);
    }, fail);

    const subs = [
      onPage((e) => {
        setUrls((u) => ({ ...u, [e.id]: e.url }));
        setLoading((l) => toggle(l, e.id, e.loading));
        setErrors((x) => toggle(x, e.id, false)); // any page activity means it is not stuck
      }),
      onSessionError((e) => {
        setErrors((x) => toggle(x, e.id, true));
        setLoading((l) => toggle(l, e.id, false));
      }),
      onDownload((e) => setDownload(e.ok ? `Downloaded ${e.name}` : `Download failed: ${e.name}`)),
      onVaultStatus(setSaveOk),
      onFlags((f) => setFlags((x) => ({ ...x, [f.id]: { can_back: f.can_back, can_forward: f.can_forward } }))),
      onShortcut((s) => latest.current.runShortcut(s)),
    ];
    const onKey = (e: KeyboardEvent) => {
      const s = shortcutFor(e);
      if (s) {
        e.preventDefault();
        latest.current.runShortcut(s);
      }
    };
    // Coming back online retries whatever got stuck.
    const onOnline = () => latest.current.errors.forEach((id) => void api.sessionRetry(id).catch(() => {}));
    window.addEventListener("keydown", onKey);
    window.addEventListener("online", onOnline);
    return () => {
      subs.forEach((s) => void s.then((off) => off()));
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("online", onOnline);
    };
  }, []);

  const cols = columnsFor(layout);
  const activeIndex = Math.max(0, sessions.findIndex((s) => s.id === activeId));
  const first = windowStart(start, activeIndex, cols, sessions.length);
  useEffect(() => setStart(first), [first]);
  const visible = useMemo(() => visibleSessions(sessions, first, cols), [sessions, first, cols]);
  const shownIds = useMemo(() => new Set(visible.map((s) => s.id)), [visible]);

  // Keep the native session webviews glued to the content area. A failed session is left out, so
  // its webview is hidden and the error panel underneath shows through.
  useEffect(() => {
    const el = contentRef.current;
    if (!el) return;
    let raf = 0;
    const push = () => {
      cancelAnimationFrame(raf);
      raf = requestAnimationFrame(() => {
        const r = el.getBoundingClientRect();
        const all = framesFor(visible, { x: r.left, y: r.top, w: r.width, h: r.height });
        setPlaced(all.map((f) => ({ ...f, x: f.x - r.left, y: f.y - r.top })));
        const live = view === "sessions" ? all.filter((f) => !errors.has(f.id)) : [];
        api.setFrames(live).catch(fail);
      });
    };
    const ro = new ResizeObserver(push);
    ro.observe(el);
    push();
    return () => {
      ro.disconnect();
      cancelAnimationFrame(raf);
    };
  }, [visible, errors, view]);

  const active = sessions.find((s) => s.id === activeId) ?? null;
  const address = active ? (urls[active.id] ?? active.url) : "";
  const titleOf = (id: string) => sessions.find((s) => s.id === id)?.title ?? "This session";

  return (
    <div class="app">
      <TabStrip
        sessions={sessions}
        activeId={activeId}
        shownIds={shownIds}
        loadingIds={loading}
        errorIds={errors}
        onSelect={select}
        onRename={(id, title) => {
          setSessions((l) => l.map((s) => (s.id === id ? { ...s, title: title.trim() || s.title } : s)));
          run(api.renameSession(id, title));
        }}
        onRemove={(id) => {
          const next = sessions.filter((s) => s.id !== id);
          setSessions(next);
          if (id === activeId) setActiveId(next[0]?.id ?? null);
          run(api.removeSession(id));
        }}
        onAdd={() => {
          setView("sessions");
          setAdding(true);
        }}
        onMove={(id, to) => {
          setSessions((l) => moveItem(l, l.findIndex((s) => s.id === id), to));
          run(api.moveSession(id, to));
        }}
      />
      <Toolbar
        url={address}
        adding={adding}
        hasActive={!!active}
        canBack={active ? (flags[active.id]?.can_back ?? true) : false}
        canForward={active ? (flags[active.id]?.can_forward ?? true) : false}
        layout={layout}
        error={error}
        focusTick={focusTick}
        settingsOpen={view === "settings"}
        onSettings={() => setView((v) => (v === "settings" ? "sessions" : "settings"))}
        historyOpen={view === "history"}
        onHistory={() => setView((v) => (v === "history" ? "sessions" : "history"))}
        isolated={newIsolated}
        onIsolated={setNewIsolated}
        toast={download ? { text: download, onClick: () => void api.openPath("downloads") } : null}
        onNav={(n: Nav) => active && run(api.sessionNav(active.id, n))}
        onSubmit={async (value) => {
          setError("");
          try {
            if (adding) {
              const s = await api.addSession("", value, newIsolated);
              setSessions((l) => [...l, s]);
              select(s.id);
            } else if (active) {
              const r = await api.navigate(active.id, value);
              setSessions((l) => l.map((s) => (s.id === active.id ? { ...s, url: r.url } : s)));
            }
          } catch (e) {
            fail(e);
          }
        }}
        onCancelAdd={() => setAdding(false)}
        onLayout={(l) => {
          setLayout(l);
          run(api.setLayout(l));
        }}
        onLock={doLock}
        onQuit={() => run(api.lockAndQuit())}
      />
      {!saveOk && (
        <div class="banner" role="alert">
          Can’t save your logins right now. Is the drive still connected? Threadix keeps retrying.
        </div>
      )}
      <main class="content" ref={contentRef}>
        {view === "settings" ? (
          <SettingsView onDone={() => setView("sessions")} />
        ) : view === "history" ? (
          <HistoryView
            onDone={() => setView("sessions")}
            onOpen={async (url) => {
              setError("");
              try {
                if (active) {
                  const r = await api.navigate(active.id, url);
                  setSessions((l) => l.map((x) => (x.id === active.id ? { ...x, url: r.url } : x)));
                  select(active.id);
                } else {
                  const s = await api.addSession("", url, false);
                  setSessions((l) => [...l, s]);
                  select(s.id);
                }
              } catch (e) {
                fail(e);
              }
            }}
          />
        ) : (
          <>
            {sessions.length === 0 && <p class="muted">No sessions yet. Press + and enter an address.</p>}
            {placed
              .filter((f) => errors.has(f.id))
              .map((f) => (
                <div key={f.id} class="err-panel" style={{ left: `${f.x}px`, top: `${f.y}px`, width: `${f.w}px`, height: `${f.h}px` }}>
                  <strong>{titleOf(f.id)} didn’t finish loading</strong>
                  <span class="muted">Check your connection. It will retry when you’re back online.</span>
                  <button
                    class="primary"
                    onClick={() => {
                      setErrors((x) => toggle(x, f.id, false));
                      run(api.sessionRetry(f.id));
                    }}
                  >
                    Try again
                  </button>
                </div>
              ))}
          </>
        )}
      </main>
    </div>
  );
}
