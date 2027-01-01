import { useEffect, useRef, useState } from "react";
import { mergeHistory, parseChromeHistory } from "../lib/chromeHistory";
import { call, IS_TAURI } from "../lib/tauri";
import { ENGINES } from "../lib/url";
import { Row, Segmented, Swatches, Toggle } from "../components/Controls";
import { Icon } from "../components/Icon";
import { toast } from "../features/panes/toast";
import { updateText } from "../lib/update";
import { checkForUpdate, restartToUpdate, useUpdate } from "../state/update";
import { PageHead } from "../components/List";
import { SHORTCUT_LIST } from "../state/commands";
import { patchSettings, useSettings } from "../state/settings";
import { MAX_HISTORY, useApp } from "../state/store";
import type { EngineId, Settings } from "../types";
import { defaultUnit, geocode } from "./Weather";
import { EXTRA_SECTIONS } from "./settings";

const SECTIONS: readonly (readonly [string, string])[] = [
  ["general", "General"],
  ["appearance", "Appearance"],
  ["privacy", "Privacy and security"],
  ["ai", "AI panes"],
  ["shortcuts", "Shortcuts"],
  ["downloads", "Downloads"],
  ...EXTRA_SECTIONS.map((x) => [x.id, x.label] as const),
  ["about", "About"],
];

export function SettingsPage({ section }: { section?: string }) {
  const s = useSettings();
  const update = useUpdate((u) => u.now);
  const historyN = useApp((x) => x.history.length);
  const [imported, setImported] = useState("");
  const importHistory = async (file: File | undefined) => {
    if (!file) return;
    try {
      setImported("Reading…");
      const found = parseChromeHistory(new Uint8Array(await file.arrayBuffer()));
      useApp.setState((x) => ({ history: mergeHistory(x.history, found, MAX_HISTORY) }));
      setImported(`Read ${found.length.toLocaleString()} addresses. The ${MAX_HISTORY.toLocaleString()} most used are kept.`);
    } catch (e) {
      setImported(e instanceof Error && e.name !== "NotReadableError" ? e.message : "Could not read it. Close that browser first.");
    }
  };
  const scroller = useRef<HTMLElement>(null);
  const [current, setCurrent] = useState<string>("general");
  const [info, setInfo] = useState<{ version: string; tauri: string; os: string; arch: string; portable?: boolean } | null>(null);
  const [city, setCity] = useState("");
  const [cityMsg, setCityMsg] = useState("");
  const set = <K extends keyof Settings>(k: K, v: Settings[K]) => patchSettings({ [k]: v } as Partial<Settings>);

  useEffect(() => {
    void call<typeof info>("app_info").then((i) => setInfo(i ?? { version: "", tauri: "2", os: "browser", arch: "" }));
  }, []);

  const jump = (id: string, smooth = true) => scroller.current?.querySelector(`#sec-${id}`)?.scrollIntoView({ behavior: smooth ? "smooth" : "auto", block: "start" });
  useEffect(() => {
    if (section) requestAnimationFrame(() => jump(section, false));
  }, [section]);

  // scroll-spy: highlight the section nearest the top
  const onScroll = () => {
    const root = scroller.current;
    if (!root) return;
    const top = root.getBoundingClientRect().top + 90;
    let cur: string = SECTIONS[0][0];
    for (const [id] of SECTIONS) {
      const el = root.querySelector(`#sec-${id}`);
      if (el && el.getBoundingClientRect().top <= top) cur = id;
    }
    if (root.scrollTop + root.clientHeight >= root.scrollHeight - 4) cur = SECTIONS[SECTIONS.length - 1][0];
    setCurrent(cur);
  };

  const saveCity = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!city.trim()) return;
    if (!s.weatherOk) return setCityMsg("Allow the weather service first.");
    setCityMsg("Searching…");
    try {
      const g = await geocode(city.trim());
      if (!g) return setCityMsg("Couldn’t find that place.");
      set("weather", { ...g, unit: s.weather?.unit ?? defaultUnit() });
      setCity("");
      setCityMsg("");
    } catch {
      setCityMsg("Couldn’t reach the forecast service.");
    }
  };

  const tileField = (key: keyof Settings["tiles"], label: string) => (
    <Row title={label} hint="">
      <input className="field wide" value={s.tiles[key]} spellCheck={false} aria-label={`${label} address`} onChange={(e) => set("tiles", { ...s.tiles, [key]: e.target.value })} />
    </Row>
  );

  return (
    <main className="pg" ref={scroller} onScroll={onScroll}>
      <nav className="sn" aria-label="Settings sections">
        {SECTIONS.map(([id, label]) => (
          <button key={id} className={current === id ? "on" : ""} aria-current={current === id ? "true" : undefined} onClick={() => jump(id)}>
            {label}
          </button>
        ))}
      </nav>

      <div className="ct">
        <PageHead title="Settings" />

        <section id="sec-general">
          <div className="sec2">General</div>
          <div className="card">
            <Row title="Search engine" hint="Used when you type something that isn’t an address">
              <Segmented<EngineId> label="Search engine" value={s.searchEngine} onChange={(v) => set("searchEngine", v)} options={(Object.keys(ENGINES) as EngineId[]).map((k) => ({ value: k, label: ENGINES[k].name.replace(" Search", "") }))} />
            </Row>
            <Row title="Default browser" hint={info?.portable ? "Windows cannot make the portable copy the default. Install Threadix with its setup file" : "Opens Windows Settings, where you choose Threadix"}>
              <button className="btn" disabled={!!info?.portable} onClick={() => void call("open_default_apps").catch(() => {})}>Open Windows settings</button>
            </Row>
            <Row title="On startup" hint="What opens when you launch Threadix">
              <Segmented label="On startup" value={s.startup} onChange={(v) => set("startup", v)} options={[{ value: "restore", label: "Last session" }, { value: "newtab", label: "New tab" }, { value: "page", label: "A page" }]} />
              {s.startup === "page" && <input className="field" aria-label="Start page address" placeholder="https://example.com" value={s.startUrl} onChange={(e) => set("startUrl", e.target.value)} />}
            </Row>
            <Row title="Your name" hint="Shown in the New Tab greeting">
              <input className="field" value={s.userName} placeholder="Optional" aria-label="Your name" onChange={(e) => set("userName", e.target.value)} />
            </Row>
            {!s.weatherOk && (
              <Row title="Weather forecast" hint="Show a forecast for your city. The city you enter is sent to Open-Meteo.">
                <button type="button" className="btn pri" onClick={() => patchSettings({ weatherOk: true })}>Allow</button>
              </Row>
            )}
            <Row title="Weather" hint={s.weather ? `${s.weather.city}` : "Add a city to show a forecast on New Tab"}>
              <form onSubmit={saveCity} style={{ display: "flex", gap: 8, alignItems: "center" }}>
                <input className="field" value={city} placeholder={s.weather ? "Change city" : "City"} aria-label="Weather city" onChange={(e) => setCity(e.target.value)} />
                <Segmented label="Temperature unit" value={s.weather?.unit ?? defaultUnit()} onChange={(u) => s.weather && set("weather", { ...s.weather, unit: u })} options={[{ value: "c", label: "°C" }, { value: "f", label: "°F" }]} />
              </form>
            </Row>
            {cityMsg && <div className="rw"><small>{cityMsg}</small></div>}
          </div>
          <div className="sec2">Home tiles</div>
          <div className="card">
            {tileField("mail", "Mail")}
            {tileField("calendar", "Calendar")}
            {tileField("docs", "Docs")}
            {tileField("repos", "Repos")}
          </div>
        </section>

        <section id="sec-appearance">
          <div className="sec2">Appearance</div>
          <div className="card">
            <Row title="Theme" hint="OLED keeps the background near-black">
              <Segmented label="Theme" value={s.theme} onChange={(v) => set("theme", v)} options={[{ value: "oled", label: "OLED" }, { value: "dim", label: "Dim" }, { value: "light", label: "Light" }]} />
            </Row>
            <Row title="Accent color" hint="Used for focus, progress and active items">
              <Swatches value={s.accent} onChange={(c) => set("accent", c)} />
            </Row>
            <Row title="Density" hint="Spacing in the toolbar and lists">
              <Segmented label="Density" value={s.density} onChange={(v) => set("density", v)} options={[{ value: "comfortable", label: "Comfortable" }, { value: "compact", label: "Compact" }]} />
            </Row>
          </div>
        </section>

        <section id="sec-privacy">
          <div className="sec2">Privacy and security</div>
          <div className="card">
            <Row title="Block trackers" hint="Stops known third-party trackers and ad scripts on every site">
              <Toggle label="Block trackers" on={s.blockTrackers} onChange={(v) => set("blockTrackers", v)} />
            </Row>
            <Row title="Clear data on exit" hint="Cookies and site data are removed when you quit">
              <Toggle label="Clear data on exit" on={s.clearOnExit} onChange={(v) => set("clearOnExit", v)} />
            </Row>
            <Row title="Search suggestions from Google" hint="Sends what you type in the address bar to Google. Never in private tabs, and never addresses">
              <Toggle label="Search suggestions from Google" on={s.searchSuggestions} onChange={(v) => set("searchSuggestions", v)} />
            </Row>
            <Row title="Extensions" hint="Add an ad blocker or a password manager from the Chrome Web Store">
              <button className="btn" onClick={() => useApp.getState().openInternal("extensions")}>Manage</button>
            </Row>
            <Row title="Send Do Not Track" hint="Asks sites not to follow you (also sets Global Privacy Control)">
              <Toggle label="Send Do Not Track" on={s.sendDnt} onChange={(v) => set("sendDnt", v)} />
            </Row>
            <Row title="Import history" hint={imported || "Close Chrome, then choose the file named History in %LOCALAPPDATA%\\Google\\Chrome\\User Data\\Default"}>
              <label className="btn">
                Choose file
                <input type="file" hidden aria-label="Import history" onChange={(e) => (void importHistory(e.target.files?.[0]), (e.target.value = ""))} />
              </label>
            </Row>
            <Row title="Browsing history" hint={`${historyN.toLocaleString()} page${historyN === 1 ? "" : "s"} remembered on this device`}>
              <button className="btn" onClick={() => useApp.getState().openInternal("history")} disabled={historyN === 0}>Open history</button>
            </Row>
          </div>
        </section>

        <section id="sec-ai">
          <div className="sec2">AI panes</div>
          <div className="card">
            <Row title="Default layout" hint="Panes opened by the workstation">
              <Segmented<2 | 3 | 4> label="Default pane count" value={s.paneCount} onChange={(v) => set("paneCount", v)} options={[{ value: 2, label: "2" }, { value: 3, label: "3" }, { value: 4, label: "4" }]} />
            </Row>
            <Row title="Sync scrolling" hint="Open AI panes scroll together. Each site can then tell how far down the others are.">
              <Toggle label="Sync scrolling" on={s.syncScroll} onChange={(v) => set("syncScroll", v)} />
            </Row>
          </div>
        </section>

        <section id="sec-shortcuts">
          <div className="sec2">Shortcuts</div>
          <div className="card">
            {SHORTCUT_LIST.map((k) => (
              <div className="kbd-row" key={k.label}>
                <span className="kbd-l"><Icon name={k.icon} /> {k.label}</span>
                <span className="keys">
                  {k.combos.map((combo, i) => (
                    <span key={combo.join("+")} style={{ display: "contents" }}>
                      {i > 0 && <span className="or">or</span>}
                      {combo.map((x) => <kbd key={x}>{x}</kbd>)}
                    </span>
                  ))}
                </span>
              </div>
            ))}
          </div>
        </section>

        <section id="sec-downloads">
          <div className="sec2">Downloads</div>
          <div className="card">
            <Row title="Save files to" hint={s.downloadDir ?? "Your system Downloads folder"}>
              <div style={{ display: "flex", gap: 8 }}>
                <input className="field wide" value={s.downloadDir ?? ""} placeholder="Default location" spellCheck={false} aria-label="Download folder" onChange={(e) => set("downloadDir", e.target.value.trim() || null)} />
                <button className="btn" onClick={() => call("downloads_open_folder")} disabled={!IS_TAURI}>Open</button>
              </div>
            </Row>
          </div>
        </section>

        {EXTRA_SECTIONS.map(({ id, label, Component }) => (
          <section id={`sec-${id}`} key={id}>
            <div className="sec2">{label}</div>
            <div className="card">
              <Component />
            </div>
          </section>
        ))}

        <section id="sec-about">
          <div className="sec2">About</div>
          <div className="card">
            <div className="about">
              <div className="mark" />
              <div>
                <h3>Threadix</h3>
                <p>
                  Version {info?.version ?? "…"} · Tauri {info?.tauri ?? ""} · {info?.os} {info?.arch}{info?.portable ? " · portable" : ""}
                </p>
                <p>A private browser with a multi-pane AI workstation.</p>
              </div>
            </div>
            <Row title="Updates" hint={updateText(update)}>
              {update?.step === "ready" ? (
                <button className="btn pri" onClick={restartToUpdate}>Restart to update</button>
              ) : update?.step === "available" ? (
                <button className="btn pri" onClick={() => useApp.getState().openUrl(update.page, { newTab: true })}>Open its page</button>
              ) : (
                <button className="btn" disabled={update?.step === "checking" || update?.step === "downloading"} onClick={() => void checkForUpdate().catch(toast)}>Check now</button>
              )}
            </Row>
            <Row title="Check for updates automatically" hint="Asks GitHub every few hours. Nothing about you is sent.">
              <Toggle label="Check for updates automatically" on={s.autoUpdate} onChange={(v) => set("autoUpdate", v)} />
            </Row>
          </div>
        </section>
      </div>
    </main>
  );
}
