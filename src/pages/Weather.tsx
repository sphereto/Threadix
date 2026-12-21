import { useEffect, useState } from "react";
import { patchSettings, useSettings } from "../state/settings";

const WMO: Record<number, string> = {
  0: "Clear sky", 1: "Mostly clear", 2: "Partly cloudy", 3: "Overcast", 45: "Fog", 48: "Fog",
  51: "Light drizzle", 53: "Drizzle", 55: "Heavy drizzle", 56: "Freezing drizzle", 57: "Freezing drizzle",
  61: "Light rain", 63: "Rain", 65: "Heavy rain", 66: "Freezing rain", 67: "Freezing rain",
  71: "Light snow", 73: "Snow", 75: "Heavy snow", 77: "Snow grains",
  80: "Rain showers", 81: "Rain showers", 82: "Violent showers", 85: "Snow showers", 86: "Snow showers",
  95: "Thunderstorm", 96: "Thunderstorm", 99: "Thunderstorm",
};

interface Wx { t: number; code: number; hi: number; lo: number; at: number }
const cache = new Map<string, Wx>();

export async function geocode(q: string): Promise<{ city: string; lat: number; lon: number } | null> {
  const r = await fetch(`https://geocoding-api.open-meteo.com/v1/search?name=${encodeURIComponent(q)}&count=1&language=en&format=json`);
  if (!r.ok) return null;
  const j = await r.json();
  const hit = j.results?.[0];
  return hit ? { city: [hit.name, hit.admin1 && hit.admin1 !== hit.name ? hit.admin1 : hit.country].filter(Boolean).join(", "), lat: hit.latitude, lon: hit.longitude } : null;
}

export const defaultUnit = (): "c" | "f" => (/^en-US/i.test(navigator.language) ? "f" : "c");

export function WeatherConsent() {
  return (
    <div className="hint consent">
      <span>Show a forecast for your city. The city you enter is sent to Open-Meteo.</span>
      <button type="button" className="btn pri" onClick={() => patchSettings({ weatherOk: true })}>Allow</button>
    </div>
  );
}

export function WeatherWidget() {
  const ok = useSettings((s) => s.weatherOk);
  const w = useSettings((s) => s.weather);
  const [data, setData] = useState<Wx | null>(null);
  const [err, setErr] = useState(false);
  const [editing, setEditing] = useState(false);
  const [q, setQ] = useState("");
  const [busy, setBusy] = useState(false);
  const [notFound, setNotFound] = useState(false);

  useEffect(() => {
    if (!w || !ok) return;
    const key = `${w.lat},${w.lon},${w.unit}`;
    const hit = cache.get(key);
    if (hit) setData(hit);
    let alive = true;
    const load = async () => {
      try {
        const url =
          `https://api.open-meteo.com/v1/forecast?latitude=${w.lat}&longitude=${w.lon}` +
          `&current=temperature_2m,weather_code&daily=temperature_2m_max,temperature_2m_min` +
          `&temperature_unit=${w.unit === "f" ? "fahrenheit" : "celsius"}&timezone=auto&forecast_days=1`;
        const r = await fetch(url);
        if (!r.ok) throw new Error(String(r.status));
        const j = await r.json();
        const next: Wx = {
          t: Math.round(j.current.temperature_2m),
          code: j.current.weather_code,
          hi: Math.round(j.daily.temperature_2m_max[0]),
          lo: Math.round(j.daily.temperature_2m_min[0]),
          at: Date.now(),
        };
        cache.set(key, next);
        if (alive) {
          setData(next);
          setErr(false);
        }
      } catch {
        if (alive) setErr(true);
      }
    };
    if (!hit || Date.now() - hit.at > 15 * 60_000) void load();
    const id = setInterval(load, 20 * 60_000);
    return () => {
      alive = false;
      clearInterval(id);
    };
  }, [w, ok]);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!q.trim()) return;
    setBusy(true);
    setNotFound(false);
    try {
      const g = await geocode(q.trim());
      if (!g) return setNotFound(true);
      patchSettings({ weather: { ...g, unit: w?.unit ?? defaultUnit() } });
      setEditing(false);
      setQ("");
    } catch {
      setNotFound(true);
    } finally {
      setBusy(false);
    }
  };

  const showForm = !w || editing;
  return (
    <div className="w wx">
      <div className="wx-head">
        <span className="k" title={w?.city}>Weather{w && !editing ? ` · ${w.city.split(",")[0]}` : ""}</span>
        {w && (
          <button onClick={() => setEditing((v) => !v)} aria-label="Change city">
            {editing ? "Cancel" : "Change"}
          </button>
        )}
      </div>
      {!ok ? (
        <WeatherConsent />
      ) : showForm ? (
        <div>
          <form onSubmit={submit}>
            <input autoFocus={editing} value={q} onChange={(e) => setQ(e.target.value)} placeholder="Add your city for the forecast" aria-label="City" disabled={busy} />
            <button className="btn pri" type="submit" disabled={busy || !q.trim()}>{busy ? "…" : "Add"}</button>
          </form>
          <div className="hint" style={{ marginTop: 6 }}>{notFound ? "Couldn't find that place — try a nearby city." : "Forecast from Open-Meteo. Only the city you type is sent."}</div>
        </div>
      ) : data ? (
        <div className="wrow">
          <span className="t">{data.t}°</span>
          <span>{WMO[data.code] ?? "—"} · H {data.hi}° L {data.lo}°</span>
        </div>
      ) : (
        <div className="hint">{err ? "Forecast unavailable right now" : "Loading forecast…"}</div>
      )}
    </div>
  );
}
