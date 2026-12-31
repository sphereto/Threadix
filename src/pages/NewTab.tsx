import { BookmarkRow } from "../components/BookmarksBar";
import { useCallback, useEffect, useMemo, useState } from "react";
import { call } from "../lib/tauri";
import { ago, dayKey, duration, greeting, memory } from "../lib/format";
import { hostOf } from "../lib/url";
import { Favicon } from "../components/Favicon";
import { Icon } from "../components/Icon";
import { useApp } from "../state/store";
import { useSettings } from "../state/settings";
import { timeIn, WALLPAPERS } from "../lib/home";
import { inert } from "../lib/inert";
import { setEditing, useHome } from "../state/home";
import { Editor } from "./home/Editor";
import { Grid } from "./home/Grid";
import { Opened, Pile, type StackItem } from "./home/Stack";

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

const MOST = 100;

export function NewTab() {
  const now = useClock();
  const name = useSettings((s) => s.userName);
  const engine = useSettings((s) => s.searchEngine);
  const history = useApp((s) => s.history);
  const notices = useApp((s) => s.notices);
  const usage = useApp((s) => s.usage);
  const tabsN = useApp((s) => s.tabs.length);
  const { home, image, editing } = useHome();
  const mem = useMemoryStat();
  const [q, setQ] = useState("");
  const [open, setOpen] = useState<"recent" | "notices" | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const close = useCallback(() => setOpen(null), []);
  // leaving the page ends the editing, and the last change is kept
  useEffect(() => () => setEditing(false), []);

  const today = usage[dayKey()] ?? { online: 0, trackers: 0 };
  const { show } = home;
  // imported pages are kept by use, not by date
  const latest = useMemo(() => [...history].sort((a, b) => b.ts - a.ts).slice(0, MOST), [history]);
  const recent: StackItem[] = latest.map((h) => ({ id: h.url, title: h.title || hostOf(h.url), when: ago(h.ts), icon: <Favicon letter={h.title || hostOf(h.url)} />, open: () => useApp.getState().openUrl(h.url) }));
  const news: StackItem[] = notices.slice(0, MOST).map((n) => ({
    id: n.id,
    title: n.title,
    when: ago(n.ts),
    icon: <Favicon accent />,
    open: () => {
      useApp.getState().dismissNotice(n.id);
      if (n.href === "threadix://downloads") useApp.getState().openInternal("downloads");
      else if (n.href) useApp.getState().openUrl(n.href);
    },
  }));
  const clear = () => notices.forEach((n) => useApp.getState().dismissNotice(n.id));

  const go = (e: React.FormEvent) => {
    e.preventDefault();
    if (q.trim()) useApp.getState().navigate(useApp.getState().activeId, q);
  };
  // "Good morning, Alex" reads as two tones: the greeting, then the name set back
  const [hello, who] = greeting(name, now.getHours()).split(/,\s*(.*)/);
  const wall = home.wallpaper === "image" ? image && `center / cover no-repeat url("${image}")` : WALLPAPERS.find((w) => w.id === home.wallpaper)?.css;

  return (
    <main className={`home${wall ? " walled" : ""}${editing ? " editing" : ""}`}>
      {wall && (
        <div className="wall" aria-hidden="true">
          <i style={{ background: wall, filter: home.blur ? `blur(${home.blur}px)` : undefined, inset: -home.blur * 2 }} />
          <i className="veil" style={{ opacity: home.dim / 100 }} />
        </div>
      )}
      <div className="nt">
        <div className="nt-in">
          <section className="l">
            <div className="time" aria-label="Current time">{timeIn(undefined, now, home.hour24)}</div>
            {show.greeting && (
              <>
                <div className="hi-t">
                  {who ? <>{hello},<br /><span>{who}</span></> : hello}
                </div>
                <div className="sub">What’s next? Pick up where you left off or start something new.</div>
              </>
            )}

            <div className={`act${show.recent || show.notices ? "" : " bare"}`}>
              <div className="act-in" {...inert(open !== null)} data-hidden={open !== null || undefined}>
                {show.recent && (
                  <>
                    <div className="k sec">Recent activity</div>
                    <Pile items={recent} empty="Pages you visit will show up here." onExpand={() => setOpen("recent")} />
                  </>
                )}
                {show.notices && (
                  <>
                    <div className="k sec">Notifications</div>
                    <Pile items={news} empty="You’re all caught up." onExpand={() => setOpen("notices")} />
                  </>
                )}
                {show.stats && (
                  <div className="stats" role="list">
                    <div role="listitem"><span className="k">Trackers blocked</span><b>{today.trackers.toLocaleString()}</b></div>
                    <div role="listitem"><span className="k">Time online</span><b>{duration(today.online)}</b></div>
                    <div role="listitem"><span className="k">Open tabs</span><b>{tabsN}</b></div>
                    <div role="listitem"><span className="k">Memory</span><b>{memory(mem)}</b></div>
                  </div>
                )}
              </div>
              {open === "recent" && <Opened title="Recent activity" items={recent} onClose={close} />}
              {open === "notices" && <Opened title="Notifications" items={news} onClose={close} onClear={clear} onDismiss={(id) => useApp.getState().dismissNotice(id)} />}
            </div>
          </section>

          <section className="r">
            <Grid now={now} selected={selected} onSelect={setSelected} />
            {show.search && (
              <form className="search" onSubmit={go}>
                <Icon name="search" />
                <input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Search or enter address" aria-label={`Search ${engine} or enter address`} spellCheck={false} />
              </form>
            )}
            <BookmarkRow />
          </section>
        </div>
      </div>
      {editing ? (
        <Editor selected={selected} onSelect={setSelected} />
      ) : (
        <button className="ib nt-edit" title="Edit this page" aria-label="Edit home page" onClick={() => (setOpen(null), setSelected(null), setEditing(true))}>
          <Icon name="pencil" />
        </button>
      )}
    </main>
  );
}
