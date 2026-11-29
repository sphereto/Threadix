import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { api, ApiError, onDownload, onPage, type Layout, type Nav, type Session } from "../../lib/api";
import { TabStrip } from "./TabStrip";
import { Toolbar } from "./Toolbar";
import { columnsFor, framesFor, visibleSessions, windowStart } from "./layout";

interface Props {
  notice: string | null;
  onLocked: (warning: string | null) => void;
}

export function Workspace({ notice, onLocked }: Props) {
  const [sessions, setSessions] = useState<Session[]>([]);
  const [layout, setLayout] = useState<Layout>("single");
  const [activeId, setActiveId] = useState<string | null>(null);
  const [start, setStart] = useState(0);
  const [urls, setUrls] = useState<Record<string, string>>({});
  const [adding, setAdding] = useState(false);
  const [error, setError] = useState(notice ?? "");
  const [download, setDownload] = useState<string | null>(null);
  const contentRef = useRef<HTMLElement>(null);

  const fail = (e: unknown) => setError(e instanceof ApiError ? e.message : String(e));

  // initial load + events from Rust
  useEffect(() => {
    api.getWorkspace().then((w) => {
      setSessions(w.sessions);
      setLayout(w.layout);
      setActiveId(w.sessions[0]?.id ?? null);
    }, fail);
    const subs = [
      onPage((e) => setUrls((u) => ({ ...u, [e.id]: e.url }))),
      onDownload((e) => setDownload(e.ok ? `Downloaded ${e.name}` : `Download failed: ${e.name}`)),
    ];
    return () => subs.forEach((s) => void s.then((off) => off()));
  }, []);

  const cols = columnsFor(layout);
  const activeIndex = Math.max(0, sessions.findIndex((s) => s.id === activeId));
  const first = windowStart(start, activeIndex, cols, sessions.length);
  useEffect(() => setStart(first), [first]);
  const visible = useMemo(() => visibleSessions(sessions, first, cols), [sessions, first, cols]);
  const shownIds = useMemo(() => new Set(visible.map((s) => s.id)), [visible]);

  // keep the native session webviews glued to the content area
  useEffect(() => {
    const el = contentRef.current;
    if (!el) return;
    let raf = 0;
    const push = () => {
      cancelAnimationFrame(raf);
      raf = requestAnimationFrame(() => {
        const r = el.getBoundingClientRect();
        api.setFrames(framesFor(visible, { x: r.left, y: r.top, w: r.width, h: r.height })).catch(fail);
      });
    };
    const ro = new ResizeObserver(push);
    ro.observe(el);
    push();
    return () => {
      ro.disconnect();
      cancelAnimationFrame(raf);
    };
  }, [visible]);

  const active = sessions.find((s) => s.id === activeId) ?? null;
  const address = active ? (urls[active.id] ?? active.url) : "";

  const run = (p: Promise<unknown>) => p.catch(fail);

  return (
    <div class="app">
      <TabStrip
        sessions={sessions}
        activeId={activeId}
        shownIds={shownIds}
        onSelect={(id) => {
          setActiveId(id);
          setAdding(false);
        }}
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
        onAdd={() => setAdding(true)}
      />
      <Toolbar
        url={address}
        adding={adding}
        hasActive={!!active}
        layout={layout}
        error={error}
        toast={download ? { text: download, onClick: () => void api.openDownloads() } : null}
        onNav={(n: Nav) => active && run(api.sessionNav(active.id, n))}
        onSubmit={async (value) => {
          setError("");
          try {
            if (adding) {
              const s = await api.addSession("", value);
              setSessions((l) => [...l, s]);
              setActiveId(s.id);
              setAdding(false);
            } else if (active) {
              await api.navigate(active.id, value);
              setSessions((l) => l.map((s) => (s.id === active.id ? { ...s, url: value } : s)));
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
        onLock={() => run(api.lock().then((o) => onLocked(o.warning)))}
        onQuit={() => run(api.lockAndQuit())}
      />
      <main class="content" ref={contentRef}>
        {sessions.length === 0 && <p class="muted">No sessions yet. Press + and enter an address.</p>}
      </main>
    </div>
  );
}
