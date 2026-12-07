/**
 * Browser-only stand-in for the Rust backend, so the UI can be developed with
 * `npm run dev` and tested headlessly. Never loaded inside the real app.
 * Add `?demo` to the URL to preload sample data that mirrors the design mockups.
 */
import { mockEmit, mockHandlers } from "./tauri";

const H = mockHandlers();
const demo = new URLSearchParams(location.search).has("demo");
const ls = (k: string) => localStorage.getItem("threadix:" + k);

const now = Date.now();
const DEMO_DL = [
  { id: "d1", name: "brand-guidelines.pdf", path: "/dl/brand-guidelines.pdf", url: "https://cdn.example.com/brand-guidelines.pdf", host: "cdn.example.com", state: "done", bytes: 4_404_019, total: 4_404_019, speed: 0, started: now - 2 * 60e3, finished: now - 2 * 60e3, error: null },
  { id: "d2", name: "dataset-export.zip", path: "/dl/dataset-export.zip", url: "https://cdn.example.com/dataset-export.zip", host: "cdn.example.com", state: "progress", bytes: 85_983_232, total: 134_217_728, speed: 3_250_000, started: now - 30e3, finished: null, error: null },
  { id: "d3", name: "hero-render.png", path: "/dl/hero-render.png", url: "https://cdn.example.com/hero-render.png", host: "cdn.example.com", state: "done", bytes: 1_887_436, total: 1_887_436, speed: 0, started: now - 3600e3, finished: now - 3600e3, error: null },
  { id: "d4", name: "meeting-notes.docx", path: "/dl/meeting-notes.docx", url: "https://files.example.com/meeting-notes.docx", host: "files.example.com", state: "done", bytes: 88_064, total: 88_064, speed: 0, started: now - 26 * 3600e3, finished: now - 26 * 3600e3, error: null },
  { id: "d5", name: "setup-1.4.2.exe", path: "/dl/setup-1.4.2.exe", url: "https://files.example.com/setup-1.4.2.exe", host: "files.example.com", state: "failed", bytes: 0, total: null, speed: 0, started: now - 27 * 3600e3, finished: now - 27 * 3600e3, error: "network interrupted" },
];

H.settings_get = () => {
  const saved = JSON.parse(ls("settings") ?? "{}");
  return demo ? { weather: { city: "Lisbon, Portugal", lat: 38.72, lon: -9.14, unit: "c" }, userName: "Alex", ...saved } : saved;
};
H.settings_patch = ({ patch }: any) => {
  const next = { ...JSON.parse(ls("settings") ?? "{}"), ...patch };
  localStorage.setItem("threadix:settings", JSON.stringify(next));
  queueMicrotask(() => mockEmit("settings://changed", { ...H.settings_get({}) as object, ...next }));
  return next;
};
H.kv_get = ({ key }: any) => {
  if (demo && key === "app") {
    const t = (id: string, title: string, url: string) => ({ id, kind: "web", url, title, loading: false, canBack: true, canFwd: false });
    return JSON.stringify({
      tabs: [{ id: "n1", kind: "newtab", url: "", title: "New Tab", loading: false, canBack: false, canFwd: false }, t("p1", "Project board", "https://board.example.com/p/12"), t("p2", "Design notes", "https://notes.example.com/design"), t("p3", "Weather", "https://weather.example.com")],
      activeId: "n1",
      history: [
        { url: "https://board.example.com/p/12", title: "Project board", ts: now - 2 * 60e3, visits: 4 },
        { url: "https://notes.example.com/design", title: "Design notes", ts: now - 40 * 60e3, visits: 2 },
        { url: "https://weather.example.com", title: "Weather", ts: now - 3 * 3600e3, visits: 1 },
      ],
      notices: [
        { id: "x1", title: "Downloaded brand-guidelines.pdf", ts: now - 5 * 60e3, kind: "download", href: "threadix://downloads" },
        { id: "x2", title: "Trackers blocked on 3 sites", ts: now - 40 * 60e3, kind: "info" },
      ],
      usage: Object.fromEntries([5, 4, 3, 2, 1, 0].map((d, i) => {
        const dt = new Date(); dt.setDate(dt.getDate() - d);
        const k = `${dt.getFullYear()}-${String(dt.getMonth() + 1).padStart(2, "0")}-${String(dt.getDate()).padStart(2, "0")}`;
        return [k, { online: [2.7, 4.2, 3.3, 5.1, 3.6, 3.2][i] * 3600, trackers: i === 5 ? 128 : 40 }];
      })),
    });
  }
  return ls("kv-" + key);
};
H.kv_set = ({ key, value }: any) => localStorage.setItem("threadix:kv-" + key, value);
H.downloads_list = () => (demo ? DEMO_DL : []);
H.app_info = () => ({ version: "0.1.0", tauri: "2.13", os: "browser", arch: "preview" });
H.app_stats = () => ({ memoryBytes: 412 * 1048576, processes: 6 });
H.win_toggle_maximize = () => false;
H.win_is_maximized = () => false;

if (demo) {
  // canned forecast so screenshots match the mockup without network access
  const realFetch = window.fetch.bind(window);
  window.fetch = (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (url.includes("api.open-meteo.com"))
      return Promise.resolve(new Response(JSON.stringify({ current: { temperature_2m: 31, weather_code: 2 }, daily: { temperature_2m_max: [33], temperature_2m_min: [25] } })));
    return realFetch(input, init);
  };
}
