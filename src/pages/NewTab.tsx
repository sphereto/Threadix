import { useEffect, useMemo, useRef, useState } from "react";
import { call } from "../lib/tauri";
import { ago, dayKey, duration, greeting, memory } from "../lib/format";
import { hostOf } from "../lib/url";
import { Favicon } from "../components/Favicon";
import { Icon, type IconName } from "../components/Icon";
import { useApp } from "../state/store";
import { useSettings } from "../state/settings";
import { WeatherWidget } from "./Weather";

function useClock() {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    let t: ReturnType<typeof setTimeout>;
    const tick = () => {
      const n = new Date();
      setNow(n);
      t = setTimeout(tick, 60_000 - (n.getSeconds() * 1000 + n.getMilliseconds()) + 50);
    };
    tick();
    return () => clearTimeout(t);
  }, []);
  return now;
}

function useMemoryStat() {
  const [mem, setMem] = useState(0);
  useEffect(() => {
    let alive = true;
    const load = () => void call<{ memoryBytes: number }>("app_stats").then((s) => alive && setMem(s?.memoryBytes ?? 0));
    load();
    const id = setInterval(load, 10_000);
    return () => {
      alive = false;
      clearInterval(id);
    };
  }, []);
  return mem;
}

function Stack<T extends { id: string }>({
  items,
  empty,
  render,
  onOpen,
}: {
  items: T[];
  empty: string;
  render: (x: T) => React.ReactNode;
  onOpen: (x: T) => void;
}) {
  if (items.length === 0) return <div className="empty-c">{empty}</div>;
  const [first, second, third] = items;
  return (
    <div className={`stk fan${items.length === 1 ? " one" : ""}`}>
      {items.length > 2 && <div className="c b2">{third && <FanRow x={third} render={render} onOpen={onOpen} />}</div>}
      {items.length > 1 && <div className="c b1">{second && <FanRow x={second} render={render} onOpen={onOpen} />}</div>}
      <button className="c f row" onClick={() => onOpen(first)}>
        {render(first)}
      </button>
    </div>
  );
}

function FanRow<T extends { id: string }>({ x, render, onOpen }: { x: T; render: (x: T) => React.ReactNode; onOpen: (x: T) => void }) {
  return (
    <button className="row" style={{ background: "none", border: 0, height: "100%", padding: 0 }} onClick={() => onOpen(x)}>
      {render(x)}
    </button>
  );
}

const QA_ICONS: Record<string, IconName> = { "s-news": "news", "s-videos": "video", "s-maps": "map" };

export function NewTab() {
  const now = useClock();
  const name = useSettings((s) => s.userName);
  const tiles = useSettings((s) => s.tiles);
  const engine = useSettings((s) => s.searchEngine);
  const history = useApp((s) => s.history);
  const notices = useApp((s) => s.notices);
  const usage = useApp((s) => s.usage);
  const tabsN = useApp((s) => s.tabs.length);
  const shortcuts = useApp((s) => s.shortcuts);
  const mem = useMemoryStat();
  const [adding, setAdding] = useState(false);
  const [ctx, setCtx] = useState<{ id: string; x: number; y: number } | null>(null);
  const [q, setQ] = useState("");

  const recent = useMemo(() => history.slice(0, 3).map((h) => ({ ...h, id: h.url })), [history]);
  const today = usage[dayKey()] ?? { online: 0, trackers: 0 };

  const week = useMemo(() => {
    const days = Array.from({ length: 6 }, (_, i) => {
      const d = new Date();
      d.setDate(d.getDate() - (5 - i));
      return { key: dayKey(d), label: d.toLocaleDateString(undefined, { weekday: "short" }) };
    });
    const hours = days.map((d) => (usage[d.key]?.online ?? 0) / 3600);
    return { days, hours, max: Math.max(1, ...hours), total: hours.reduce((a, b) => a + b, 0) };
  }, [usage]);

  const time = now.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
  const open = (url: string) => useApp.getState().openUrl(url);
  const host = (u: string) => hostOf(u);

  useEffect(() => {
    if (!ctx) return;
    const close = () => setCtx(null);
    window.addEventListener("pointerdown", close);
    return () => window.removeEventListener("pointerdown", close);
  }, [ctx]);

  const go = (e: React.FormEvent) => {
    e.preventDefault();
    if (q.trim()) useApp.getState().navigate(useApp.getState().activeId, q);
  };

  return (
    <main className="nt">
      <section className="l">
        <div className="time" aria-label="Current time">{time}</div>
        <div className="hi-t">{greeting(name, now.getHours())}</div>
        <div className="sub">What’s next? Pick up where you left off or start something new.</div>

        <div className="k sec">Recent activity</div>
        <Stack
          items={recent}
          empty="Pages you visit will show up here."
          onOpen={(h) => open(h.url)}
          render={(h) => (
            <>
              <Favicon />
              <span>{h.title || host(h.url)}</span>
              <small>{ago(h.ts)}</small>
            </>
          )}
        />

        <div className="k sec" style={{ display: "flex", justifyContent: "space-between" }}>
          <span>Notifications</span>
          {notices.length > 0 && (
            <button className="lk" style={{ height: 14, padding: 0, font: "inherit", letterSpacing: "inherit", textTransform: "inherit" }} onClick={() => notices.forEach((n) => useApp.getState().dismissNotice(n.id))}>
              Clear
            </button>
          )}
        </div>
        <Stack
          items={notices.slice(0, 3)}
          empty="You’re all caught up."
          onOpen={(n) => {
            useApp.getState().dismissNotice(n.id);
            if (n.href === "threadix://downloads") useApp.getState().openInternal("downloads");
            else if (n.href) open(n.href);
          }}
          render={(n) => (
            <>
              <Favicon accent />
              <span>{n.title}</span>
              <small>{ago(n.ts)}</small>
            </>
          )}
        />

        <div className="stats" role="list">
          <div role="listitem"><span className="k">Trackers blocked</span><b>{today.trackers.toLocaleString()}</b></div>
          <div role="listitem"><span className="k">Time online</span><b>{duration(today.online)}</b></div>
          <div role="listitem"><span className="k">Open tabs</span><b>{tabsN}</b></div>
          <div role="listitem"><span className="k">Memory</span><b>{memory(mem)}</b></div>
        </div>
      </section>

      <section className="r">
        <div className="g">
          <WeatherWidget />

          <button className="w" style={{ gridColumn: "span 4" }} onClick={() => open(tiles.mail)} title={tiles.mail}>
            <span className="k">Mail</span>
            <div className="v s">Inbox<small>{host(tiles.mail)}</small></div>
          </button>

          <div className="w" style={{ gridColumn: "span 5", gridRow: "span 2" }}>
            <span className="k">Focus this week</span>
            <div className="bars" role="img" aria-label={`Hours online per day: ${week.days.map((d, i) => `${d.label} ${week.hours[i].toFixed(1)}`).join(", ")}`}>
              {week.hours.map((h, i) => (
                <i key={week.days[i].key} className={i === 5 ? "today" : ""} style={{ height: `${Math.max(6, (h / week.max) * 100)}%` }} title={`${week.days[i].label} · ${duration(h * 3600)}`} />
              ))}
            </div>
            <span className="mono" style={{ fontSize: 11, color: "var(--tx3)" }}>{week.total < 10 ? week.total.toFixed(1) : Math.round(week.total)}h total</span>
          </div>

          <button className="w" style={{ gridColumn: "span 7" }} onClick={() => open(tiles.calendar)} title={tiles.calendar}>
            <span className="k">Calendar</span>
            <div className="v s">
              Today<small>{now.toLocaleDateString(undefined, { weekday: "long", month: "short", day: "numeric" })}</small>
            </div>
          </button>
          <button className="w" style={{ gridColumn: "span 4" }} onClick={() => open(tiles.docs)} title={tiles.docs}>
            <span className="k">Docs</span>
            <div className="v s">Documents</div>
          </button>
          <button className="w" style={{ gridColumn: "span 3" }} onClick={() => open(tiles.repos)} title={tiles.repos}>
            <span className="k">Repos</span>
            <div className="v s">My PRs</div>
          </button>
        </div>

        <form className="search" onSubmit={go}>
          <Icon name="search" />
          <input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Search or enter address" aria-label={`Search ${engine} or enter address`} spellCheck={false} />
        </form>

        <div className="qa">
          {shortcuts.map((s) => (
            <button
              key={s.id}
              className="ib"
              title={`${s.title} — ${host(s.url)}`}
              aria-label={s.title}
              onClick={() => open(s.url)}
              onContextMenu={(e) => {
                e.preventDefault();
                setCtx({ id: s.id, x: e.clientX, y: e.clientY });
              }}
            >
              {QA_ICONS[s.id] ? <Icon name={QA_ICONS[s.id]} /> : <span className="glyph">{(s.title[0] ?? "•").toUpperCase()}</span>}
            </button>
          ))}
          <button className="ib" title="AI workstation (Ctrl+Shift+A)" aria-label="AI workstation" onClick={() => useApp.getState().openWorkstation()}>
            <Icon name="split" />
          </button>
          <button className="ib" title="Add shortcut" aria-label="Add shortcut" onClick={() => setAdding(true)}>
            <Icon name="plus" />
          </button>
        </div>
      </section>

      {ctx && (
        <div className="menu-pop" style={{ position: "fixed", left: ctx.x, top: ctx.y }} onPointerDown={(e) => e.stopPropagation()}>
          <button className="danger" onClick={() => { useApp.getState().removeShortcut(ctx.id); setCtx(null); }}>
            <Icon name="trash" /> Remove shortcut
          </button>
        </div>
      )}
      {adding && <AddShortcut onClose={() => setAdding(false)} />}
    </main>
  );
}

function AddShortcut({ onClose }: { onClose: () => void }) {
  const [title, setTitle] = useState("");
  const [url, setUrl] = useState("");
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => ref.current?.focus(), []);
  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!url.trim()) return;
    useApp.getState().addShortcut(title, url);
    onClose();
  };
  return (
    <div className="modal-back" onMouseDown={onClose} onKeyDown={(e) => e.key === "Escape" && onClose()}>
      <form className="modal" onMouseDown={(e) => e.stopPropagation()} onSubmit={submit} role="dialog" aria-label="Add shortcut">
        <h3>Add shortcut</h3>
        <label><span className="k">Address</span><input ref={ref} value={url} onChange={(e) => setUrl(e.target.value)} placeholder="example.com" spellCheck={false} /></label>
        <label><span className="k">Name (optional)</span><input value={title} onChange={(e) => setTitle(e.target.value)} placeholder="Example" /></label>
        <div className="btns">
          <button type="button" className="btn" onClick={onClose}>Cancel</button>
          <button type="submit" className="btn pri" disabled={!url.trim()}>Add</button>
        </div>
      </form>
    </div>
  );
}
