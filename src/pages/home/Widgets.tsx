import { useMemo } from "react";
import { dayKey, duration } from "../../lib/format";
import { daysUntil, timeIn, type Widget } from "../../lib/home";
import { hostOf, isWebUrl } from "../../lib/url";
import { editHome, useHome } from "../../state/home";
import { useSettings } from "../../state/settings";
import { useApp } from "../../state/store";
import { WeatherWidget } from "../Weather";

const setText = (id: string, text: string) =>
  editHome((h) => ({ ...h, widgets: h.widgets.map((x) => (x.id === id ? { ...x, text: text.slice(0, 4000) } : x)) }), `note-${id}`);

function Focus({ label }: { label?: string }) {
  const usage = useApp((s) => s.usage);
  const week = useMemo(() => {
    const days = Array.from({ length: 6 }, (_, i) => {
      const d = new Date();
      d.setDate(d.getDate() - (5 - i));
      return { key: dayKey(d), label: d.toLocaleDateString(undefined, { weekday: "short" }) };
    });
    const hours = days.map((d) => (usage[d.key]?.online ?? 0) / 3600);
    return { days, hours, max: Math.max(1, ...hours), total: hours.reduce((a, b) => a + b, 0) };
  }, [usage]);
  return (
    <div className="w">
      <span className="k">{label || "Focus this week"}</span>
      <div className="bars" role="img" aria-label={`Hours online per day: ${week.days.map((d, i) => `${d.label} ${week.hours[i].toFixed(1)}`).join(", ")}`}>
        {week.hours.map((h, i) => (
          <i key={week.days[i].key} className={i === 5 ? "today" : ""} style={{ height: `${Math.max(6, (h / week.max) * 100)}%` }} title={`${week.days[i].label} · ${duration(h * 3600)}`} />
        ))}
      </div>
      <span className="total">{week.total < 10 ? week.total.toFixed(1) : Math.round(week.total)}h total</span>
    </div>
  );
}

function LinkWidget({ x, now }: { x: Widget; now: Date }) {
  const tiles = useSettings((s) => s.tiles);
  const url = (x.tile && tiles[x.tile]) || x.url || "";
  const today = x.tile === "calendar";
  return (
    <button className="w" disabled={!isWebUrl(url)} title={url} onClick={() => useApp.getState().openUrl(url)}>
      <span className="k">{hostOf(url) || "No address yet"}</span>
      <div className="v s">
        {x.label || hostOf(url) || "Link"}
        {today && <small>{now.toLocaleDateString(undefined, { weekday: "long", month: "short", day: "numeric" })}</small>}
      </div>
    </button>
  );
}

/** One widget, as it looks on the page. `editing` turns off what it does, so it can be dragged. */
export function WidgetView({ x, now, editing }: { x: Widget; now: Date; editing: boolean }) {
  const hour24 = useHome((s) => s.home.hour24);
  switch (x.type) {
    case "weather":
      return <WeatherWidget />;
    case "focus":
      return <Focus label={x.label} />;
    case "link":
      return <LinkWidget x={x} now={now} />;
    case "clock": {
      const time = timeIn(x.zone, now, hour24);
      return (
        <div className="w">
          <span className="k">{x.label || x.zone?.split("/").pop()?.replace(/_/g, " ") || "Here"}</span>
          <div className="v px">{time ?? "Unknown place"}</div>
        </div>
      );
    }
    case "countdown": {
      const n = x.day ? daysUntil(x.day, now) : null;
      return (
        <div className="w">
          <span className="k">{x.label || "Countdown"}</span>
          <div className="v px">
            {n === null ? "Pick a day" : n === 0 ? "Today" : `${Math.abs(n)} day${Math.abs(n) === 1 ? "" : "s"}`}
            {n !== null && n < 0 && <small>ago</small>}
          </div>
        </div>
      );
    }
    case "note":
      return (
        <div className="w note">
          <span className="k">{x.label || "Note"}</span>
          <textarea value={x.text ?? ""} readOnly={editing} tabIndex={editing ? -1 : 0} maxLength={4000} onChange={(e) => setText(x.id, e.target.value)} placeholder="Write something…" aria-label={x.label || "Note"} spellCheck={false} />
        </div>
      );
  }
}
