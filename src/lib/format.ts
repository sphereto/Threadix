export function bytes(n: number): string {
  if (!isFinite(n) || n <= 0) return "0 KB";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  let v = n;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  if (i === 0) return `${Math.round(v)} B`;
  const num = v >= 100 || i === 1 ? String(Math.round(v)) : v.toFixed(1).replace(/\.0$/, "");
  return `${num} ${units[i]}`;
}

export function eta(seconds: number): string {
  if (!isFinite(seconds) || seconds < 0) return "";
  if (seconds < 60) return `${Math.max(1, Math.round(seconds))} s left`;
  if (seconds < 3600) return `${Math.round(seconds / 60)} min left`;
  return `${(seconds / 3600).toFixed(1)} hr left`;
}

export function ago(ts: number, now = Date.now()): string {
  const s = Math.max(0, (now - ts) / 1000);
  if (s < 45) return "just now";
  if (s < 3600) return `${Math.round(s / 60)} min ago`;
  if (s < 86400) {
    const h = Math.round(s / 3600);
    return `${h} hr ago`;
  }
  const d = new Date(ts);
  const y = new Date(now);
  y.setDate(y.getDate() - 1);
  if (d.toDateString() === y.toDateString()) return "Yesterday";
  return d.toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

export function dayGroup(ts: number, now = Date.now()): string {
  const d = new Date(ts);
  const today = new Date(now);
  if (d.toDateString() === today.toDateString()) return "Today";
  const y = new Date(now);
  y.setDate(y.getDate() - 1);
  if (d.toDateString() === y.toDateString()) return "Yesterday";
  const diff = (now - ts) / 86400000;
  return diff < 7 ? "Earlier this week" : "Earlier";
}

/** A day by name: "Today", "Yesterday", then the date, with the year once it is not this one. */
export function dateGroup(ts: number, now = Date.now()): string {
  const g = dayGroup(ts, now);
  if (g === "Today" || g === "Yesterday") return g;
  const d = new Date(ts);
  const year = d.getFullYear() === new Date(now).getFullYear() ? undefined : "numeric";
  return d.toLocaleDateString(undefined, { weekday: "long", month: "long", day: "numeric", year });
}

export function duration(seconds: number): string {
  const m = Math.floor(seconds / 60);
  if (m < 1) return "0m";
  const h = Math.floor(m / 60);
  return h ? `${h}h ${String(m % 60).padStart(2, "0")}m` : `${m}m`;
}

export function memory(b: number): string {
  if (!b) return "—";
  const mb = b / 1048576;
  return mb >= 1024 ? `${(mb / 1024).toFixed(1)} GB` : `${Math.round(mb)} MB`;
}

export const dayKey = (d = new Date()): string =>
  `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;

export type FileCategory = "documents" | "images" | "archives" | "other";

const EXT_LABEL: Record<string, string> = { docx: "DOC", xlsx: "XLS", pptx: "PPT", jpeg: "JPG", html: "HTML", webp: "WEBP" };
const DOCS = new Set(["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "md", "csv", "rtf", "odt", "ods", "epub"]);
const IMGS = new Set(["png", "jpg", "jpeg", "gif", "webp", "svg", "avif", "heic", "bmp", "ico", "tiff"]);
const ARCH = new Set(["zip", "rar", "7z", "tar", "gz", "bz2", "xz", "iso", "dmg", "tgz"]);

export function extOf(name: string): string {
  const i = name.lastIndexOf(".");
  return i > 0 ? name.slice(i + 1).toLowerCase() : "";
}
export const fileBadge = (name: string): string => {
  const e = extOf(name);
  return (EXT_LABEL[e] ?? e.slice(0, 4)).toUpperCase() || "FILE";
};
export function fileCategory(name: string): FileCategory {
  const e = extOf(name);
  return DOCS.has(e) ? "documents" : IMGS.has(e) ? "images" : ARCH.has(e) ? "archives" : "other";
}

export function greeting(name: string, hour = new Date().getHours()): string {
  const part = hour < 5 ? "Good evening" : hour < 12 ? "Good morning" : hour < 18 ? "Good afternoon" : "Good evening";
  return name.trim() ? `${part}, ${name.trim()}` : part;
}

export const uid = (n = 8): string => {
  const a = "abcdefghijklmnopqrstuvwxyz0123456789";
  let s = "";
  const r = crypto.getRandomValues(new Uint8Array(n));
  for (let i = 0; i < n; i++) s += a[r[i] % a.length];
  return s;
};
