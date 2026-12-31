import { useEffect, useState } from "react";
import { Segmented, Toggle } from "../../components/Controls";
import { Icon } from "../../components/Icon";
import { messageOf } from "../../features/panes/toast";
import { uid } from "../../lib/format";
import { defaultHome, MAX_WIDGETS, TINTS, WALLPAPERS, WIDGETS, type Home, type Widget, type WidgetType } from "../../lib/home";
import { resolveInput } from "../../lib/url";
import { editHome, ownPicture, setEditing, undoHome, useHome } from "../../state/home";
import { patchSettings, useSettings } from "../../state/settings";

type Part = "widgets" | "wallpaper" | "page";
const PARTS: { value: Part; label: string }[] = [
  { value: "widgets", label: "Widgets" },
  { value: "wallpaper", label: "Wallpaper" },
  { value: "page", label: "Page" },
];
const SHOW: [keyof Home["show"], string][] = [
  ["greeting", "Greeting"],
  ["recent", "Recent activity"],
  ["notices", "Notifications"],
  ["stats", "Numbers"],
  ["search", "Search box"],
];

const zones = (): string[] => (Intl as { supportedValuesOf?(k: string): string[] }).supportedValuesOf?.("timeZone") ?? [];

function Address({ x, change }: { x: Widget; change(p: Partial<Widget>): void }) {
  const tiles = useSettings((s) => s.tiles);
  const saved = (x.tile ? tiles[x.tile] : x.url) ?? "";
  const [value, setValue] = useState(saved);
  const [bad, setBad] = useState(false);
  const save = () => {
    const r = resolveInput(value, "google");
    const ok = r?.type === "url" && /^https?:/.test(r.url);
    setBad(!ok && value.trim() !== "");
    if (!ok || r.url === saved) return;
    setValue(r.url);
    if (x.tile) patchSettings({ tiles: { ...tiles, [x.tile]: r.url } });
    else change({ url: r.url });
  };
  return (
    <label>
      Address
      <input className="field" aria-label="Address" value={value} aria-invalid={bad} placeholder="example.com" spellCheck={false} onChange={(e) => setValue(e.target.value)} onBlur={save} onKeyDown={(e) => e.key === "Enter" && save()} />
      {bad && <small role="alert">That is not a web address.</small>}
    </label>
  );
}

function Options({ x }: { x: Widget }) {
  const change = (p: Partial<Widget>) => editHome((h) => ({ ...h, widgets: h.widgets.map((w) => (w.id === x.id ? { ...w, ...p } : w)) }), `opt-${x.id}-${Object.keys(p)[0]}`);
  return (
    <div className="he-opt" role="group" aria-label={`${WIDGETS[x.type].name} options`}>
      <b>{WIDGETS[x.type].name}</b>
      {x.type !== "weather" && (
        <label>
          Name
          <input className="field" value={x.label ?? ""} maxLength={60} onChange={(e) => change({ label: e.target.value })} />
        </label>
      )}
      {x.type === "link" && <Address key={x.id} x={x} change={change} />}
      {x.type === "clock" && (
        <label>
          Place
          <select className="field" aria-label="Place" value={x.zone ?? ""} onChange={(e) => change({ zone: e.target.value || undefined })}>
            <option value="">Here</option>
            {zones().map((z) => <option key={z} value={z}>{z.replace(/_/g, " ")}</option>)}
          </select>
        </label>
      )}
      {x.type === "countdown" && (
        <label>
          Day
          <input className="field" type="date" value={x.day ?? ""} onChange={(e) => change({ day: e.target.value || undefined })} />
        </label>
      )}
      <div className="he-tints" role="radiogroup" aria-label="Colour">
        <button role="radio" aria-checked={!x.tint} aria-label="No colour" className={`none${x.tint ? "" : " on"}`} onClick={() => change({ tint: undefined })} />
        {TINTS.map((c, i) => <button key={c} role="radio" aria-checked={x.tint === c} aria-label={`Colour ${i + 1}`} className={x.tint === c ? "on" : ""} style={{ background: c }} onClick={() => change({ tint: c })} />)}
        <label className="he-any" title="Any colour"><input type="color" aria-label="Any colour" value={x.tint ?? "#444444"} onChange={(e) => change({ tint: e.target.value })} /></label>
      </div>
    </div>
  );
}

/** The panel along the bottom while the home page is being edited. Changes are kept as they are made. */
export function Editor({ selected, onSelect }: { selected: string | null; onSelect(id: string | null): void }) {
  const { home, image, undo } = useHome();
  const [part, setPart] = useState<Part>("widgets");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const current = home.widgets.find((w) => w.id === selected);

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      const typing = (e.target as HTMLElement).closest("input, textarea, select");
      if (e.key === "Escape") setEditing(false);
      else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z" && !typing) undoHome();
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);

  const add = (type: WidgetType) => {
    const id = uid();
    editHome((h) => ({ ...h, widgets: [...h.widgets, { id, type, w: WIDGETS[type].w, h: WIDGETS[type].h }] }));
    onSelect(id);
    requestAnimationFrame(() => document.querySelector(`.wg[data-id="${id}"]`)?.scrollIntoView({ block: "nearest", behavior: "smooth" }));
  };
  const pick = async (file?: File) => {
    if (!file) return;
    setError("");
    setBusy(true);
    try {
      await ownPicture(file);
    } catch (e) {
      setError(messageOf(e));
    } finally {
      setBusy(false);
    }
  };
  const wallpaper = (id: string) => editHome((h) => ({ ...h, wallpaper: id }));

  return (
    <div className="he" role="region" aria-label="Edit home page">
      <div className="he-h">
        <Segmented label="What to edit" value={part} onChange={setPart} options={PARTS} />
        <span className="he-sp" />
        <button className="lk" disabled={!undo.length} onClick={undoHome}>Undo</button>
        <button className="lk" onClick={() => (editHome(() => defaultHome()), onSelect(null))}>Start over</button>
        <button className="btn pri" onClick={() => setEditing(false)}>Done</button>
      </div>

      {part === "widgets" && (
        <>
          <div className="he-row">
            {(Object.keys(WIDGETS) as WidgetType[]).map((t) => (
              <button key={t} className="btn" disabled={home.widgets.length >= MAX_WIDGETS} onClick={() => add(t)}><Icon name="plus" /> {WIDGETS[t].name}</button>
            ))}
          </div>
          {current ? <Options key={current.id} x={current} /> : <p className="he-tip">Drag a widget to move it, or its corner to size it. Choose one to change it.</p>}
        </>
      )}

      {part === "wallpaper" && (
        <>
          <div className="he-row" role="radiogroup" aria-label="Wallpaper">
            <button className={`he-wall none${home.wallpaper ? "" : " on"}`} role="radio" aria-checked={!home.wallpaper} onClick={() => wallpaper("")}><span>None</span></button>
            {WALLPAPERS.map((w) => (
              <button key={w.id} className={`he-wall${home.wallpaper === w.id ? " on" : ""}`} role="radio" aria-checked={home.wallpaper === w.id} style={{ background: w.css }} onClick={() => wallpaper(w.id)}><span>{w.name}</span></button>
            ))}
            {image && <button className={`he-wall${home.wallpaper === "image" ? " on" : ""}`} role="radio" aria-checked={home.wallpaper === "image"} style={{ backgroundImage: `url("${image}")` }} onClick={() => wallpaper("image")}><span>Yours</span></button>}
            <label className="btn he-file">
              {busy ? "Adding…" : "Choose a picture"}
              <input type="file" accept="image/*" hidden disabled={busy} aria-label="Choose a picture" onChange={(e) => (void pick(e.target.files?.[0]), (e.target.value = ""))} />
            </label>
          </div>
          {error && <p className="he-tip bad" role="alert">{error}</p>}
          <div className="he-row">
            <label className="he-range">Dim <input type="range" min={0} max={80} value={home.dim} disabled={!home.wallpaper} onChange={(e) => editHome((h) => ({ ...h, dim: +e.target.value }), "dim")} /></label>
            <label className="he-range">Blur <input type="range" min={0} max={24} value={home.blur} disabled={!home.wallpaper} onChange={(e) => editHome((h) => ({ ...h, blur: +e.target.value }), "blur")} /></label>
          </div>
        </>
      )}

      {part === "page" && (
        <div className="he-row">
          {SHOW.map(([k, label]) => (
            <span key={k} className="he-tg">{label} <Toggle label={label} on={home.show[k]} onChange={(on) => editHome((h) => ({ ...h, show: { ...h.show, [k]: on } }))} /></span>
          ))}
          <span className="he-tg">24-hour clock <Toggle label="24-hour clock" on={home.hour24} onChange={(hour24) => editHome((h) => ({ ...h, hour24 }))} /></span>
        </div>
      )}
    </div>
  );
}
