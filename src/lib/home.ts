/** What the New Tab page shows: its widgets, its wallpaper and which parts of the left side are on. */
export type WidgetType = "weather" | "link" | "focus" | "clock" | "note" | "countdown";
export type TileKey = "mail" | "calendar" | "docs" | "repos";

export interface Widget {
  id: string;
  type: WidgetType;
  /** columns (of 12) and rows */
  w: number;
  h: number;
  label?: string;
  tint?: string;
  /** link: the address, or one of the four kept in Settings */
  url?: string;
  tile?: TileKey;
  /** note */
  text?: string;
  /** clock: an IANA time zone. countdown: a day, as yyyy-mm-dd */
  zone?: string;
  day?: string;
}

export interface Home {
  widgets: Widget[];
  show: { greeting: boolean; recent: boolean; notices: boolean; stats: boolean; search: boolean };
  hour24: boolean;
  /** "" for none, "image" for your own picture, or a preset's id */
  wallpaper: string;
  dim: number;
  blur: number;
}

export const MAX_WIDGETS = 24;
export const MIN_W = 3;
export const MAX_H = 3;

export const WIDGETS: Record<WidgetType, { name: string; w: number; h: number }> = {
  weather: { name: "Weather", w: 8, h: 1 },
  link: { name: "Link", w: 4, h: 1 },
  focus: { name: "Focus this week", w: 5, h: 2 },
  clock: { name: "World clock", w: 4, h: 1 },
  note: { name: "Note", w: 5, h: 2 },
  countdown: { name: "Countdown", w: 4, h: 1 },
};

export const WALLPAPERS: { id: string; name: string; css: string }[] = [
  { id: "ember", name: "Ember", css: "radial-gradient(120% 90% at 15% 10%, #7f1d2d 0%, transparent 55%), radial-gradient(90% 90% at 90% 90%, #c2572f 0%, transparent 50%), #170b10" },
  { id: "tide", name: "Tide", css: "radial-gradient(110% 90% at 80% 10%, #1f6f8b 0%, transparent 55%), radial-gradient(100% 100% at 10% 95%, #1b3a6b 0%, transparent 55%), #071018" },
  { id: "moss", name: "Moss", css: "radial-gradient(110% 100% at 20% 90%, #3f6b4a 0%, transparent 55%), radial-gradient(90% 80% at 85% 15%, #8a8f4a 0%, transparent 50%), #0b120d" },
  { id: "dusk", name: "Dusk", css: "linear-gradient(170deg, #1a1b3a 0%, #4a3566 42%, #b0627a 74%, #e0a27a 100%)" },
  { id: "slate", name: "Slate", css: "linear-gradient(150deg, #2b303b 0%, #14161c 60%, #23262f 100%)" },
  { id: "paper", name: "Paper", css: "linear-gradient(160deg, #f3ece0 0%, #d9cdbb 100%)" },
];

export const TINTS = ["#7f1d2d", "#4f63c8", "#2f7d6b", "#a8653a", "#8a4a78", "#7a6a2c"];

export const defaultHome = (): Home => ({
  widgets: [
    { id: "weather", type: "weather", w: 8, h: 1 },
    { id: "mail", type: "link", w: 4, h: 1, tile: "mail", label: "Inbox" },
    { id: "focus", type: "focus", w: 5, h: 2 },
    { id: "calendar", type: "link", w: 7, h: 1, tile: "calendar", label: "Calendar" },
    { id: "docs", type: "link", w: 4, h: 1, tile: "docs", label: "Documents" },
    { id: "repos", type: "link", w: 3, h: 1, tile: "repos", label: "My PRs" },
  ],
  show: { greeting: true, recent: true, notices: true, stats: true, search: true },
  hour24: false,
  wallpaper: "",
  dim: 40,
  blur: 0,
});

const clamp = (n: unknown, lo: number, hi: number, fallback: number) => (typeof n === "number" && isFinite(n) ? Math.min(hi, Math.max(lo, Math.round(n))) : fallback);
const text = (s: unknown, max: number) => (typeof s === "string" && s ? s.slice(0, max) : undefined);

export const sized = (w: Widget, cols: number, rows: number): Widget => ({ ...w, w: clamp(cols, MIN_W, 12, w.w), h: clamp(rows, 1, MAX_H, w.h) });

/** Reads what was saved. Anything damaged or from a newer version falls back, piece by piece. */
export function readHome(raw: unknown): Home {
  const base = defaultHome();
  if (!raw || typeof raw !== "object") return base;
  const r = raw as Record<string, any>;
  const ids = new Set<string>();
  const widgets: Widget[] = [];
  for (const x of Array.isArray(r.widgets) ? r.widgets : base.widgets) {
    if (!x || typeof x.id !== "string" || !Object.keys(WIDGETS).includes(x.type) || ids.has(x.id) || widgets.length >= MAX_WIDGETS) continue;
    ids.add(x.id);
    const kind = WIDGETS[x.type as WidgetType];
    widgets.push({
      id: x.id,
      type: x.type,
      w: clamp(x.w, MIN_W, 12, kind.w),
      h: clamp(x.h, 1, MAX_H, kind.h),
      label: text(x.label, 60),
      tint: /^#[0-9a-f]{6}$/i.test(x.tint) ? x.tint : undefined,
      url: text(x.url, 2000),
      tile: ["mail", "calendar", "docs", "repos"].includes(x.tile) ? x.tile : undefined,
      text: text(x.text, 4000),
      zone: text(x.zone, 60),
      day: /^\d{4}-\d{2}-\d{2}$/.test(x.day) ? x.day : undefined,
    });
  }
  const show = { ...base.show };
  for (const k of Object.keys(show) as (keyof Home["show"])[]) if (typeof r.show?.[k] === "boolean") show[k] = r.show[k];
  return {
    widgets,
    show,
    hour24: r.hour24 === true,
    wallpaper: r.wallpaper === "image" || WALLPAPERS.some((w) => w.id === r.wallpaper) ? r.wallpaper : "",
    dim: clamp(r.dim, 0, 80, base.dim),
    blur: clamp(r.blur, 0, 24, base.blur),
  };
}

export function moveTo<T>(list: readonly T[], from: number, to: number): T[] {
  const out = [...list];
  if (from < 0 || from >= out.length) return out;
  const [x] = out.splice(from, 1);
  out.splice(Math.min(Math.max(to, 0), out.length), 0, x);
  return out;
}

/** Whole days from today to `day`, by the calendar, so a clock change never makes it one off. */
export function daysUntil(day: string, now = new Date()): number | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day);
  if (!m) return null;
  return Math.round((Date.UTC(+m[1], +m[2] - 1, +m[3]) - Date.UTC(now.getFullYear(), now.getMonth(), now.getDate())) / 86_400_000);
}

/** The time somewhere else, or null for a zone this computer does not know. */
export function timeIn(zone: string | undefined, now: Date, hour24: boolean): string | null {
  try {
    return now.toLocaleTimeString([], { hour: "numeric", minute: "2-digit", hourCycle: hour24 ? "h23" : undefined, timeZone: zone });
  } catch {
    return null;
  }
}
