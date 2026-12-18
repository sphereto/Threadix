import { BookmarkRow } from "../components/BookmarksBar";
import { useEffect, useMemo, useState } from "react";
import { call } from "../lib/tauri";
import { ago, dayKey, duration, greeting, memory } from "../lib/format";
import { hostOf } from "../lib/url";
import { Favicon } from "../components/Favicon";
import { Icon } from "../components/Icon";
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

export function NewTab() {
  const now = useClock();
  const name = useSettings((s) => s.userName);
  const tiles = useSettings((s) => s.tiles);
  const engine = useSettings((s) => s.searchEngine);
  const history = useApp((s) => s.history);
  const notices = useApp((s) => s.notices);
  const usage = useApp((s) => s.usage);
  const tabsN = useApp((s) => s.tabs.length);
  const mem = useMemoryStat();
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

  const go = (e: React.FormEvent) => {
    e.preventDefault();
    if (q.trim()) useApp.getState().navigate(useApp.getState().activeId, q);
  };

  return (
    <main className="nt">
      <div className="nt-in">
      <section className="l">
        <div className="time" aria-label="Current time">{time}</div>
        <div className="hi-t">
            {(() => {
              // "Good morning, Alex" reads as two tones: the greeting, then the name set back
              const [hello, who] = greeting(name, now.getHours()).split(/,\s*(.*)/);
              return who ? (
                <>
                  {hello},<br />
                  <span>{who}</span>
                </>
              ) : (
                hello
              );
            })()}
          </div>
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
            <span style={{ fontSize: 12, color: "var(--tx3)" }}>{week.total < 10 ? week.total.toFixed(1) : Math.round(week.total)}h total</span>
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
        <BookmarkRow />
      </section>
      </div>

    </main>
  );
}
