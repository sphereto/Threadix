import { Segmented, Swatches } from "../components/Controls";
import { Icon, type IconName } from "../components/Icon";
import { Menu, MenuItem } from "../components/Menu";
import { shortcutText } from "../lib/shortcut-text";
import { call } from "../lib/tauri";
import { sendAction } from "../state/overlay";
import { patchSettings, useSettings } from "../state/settings";
import { useUpdate } from "../state/update";

export interface PersonalData {
  /** the site of the shown page; none when there is no page to act on */
  host?: string;
  /** a private page's zoom is not remembered, so it cannot be changed here */
  private?: boolean;
  guarded?: boolean;
  closed?: boolean;
}

const go = (action: string, data?: unknown) => sendAction("settings", action, data);
const tip = (label: string, cmd: string) => (shortcutText(cmd) ? `${label} (${shortcutText(cmd)})` : label);

function Big({ icon, label, cmd, disabled }: { icon: IconName; label: string; cmd: string; disabled?: boolean }) {
  return (
    <button type="button" className="pm-b" title={tip(label, cmd)} disabled={disabled} onClick={() => go(cmd)}>
      <Icon name={icon} />
      {label}
    </button>
  );
}

function Tile({ icon, label, on, onChange }: { icon: IconName; label: string; on: boolean; onChange(v: boolean): void }) {
  return (
    <button type="button" className={`pm-t${on ? " on" : ""}`} role="switch" aria-checked={on} onClick={() => onChange(!on)}>
      <Icon name={icon} />
      <span>{label}</span>
      <small aria-hidden="true">{on ? "On" : "Off"}</small>
    </button>
  );
}

/** The menu at the end of the toolbar: you, this page, your things, and the switches used most. */
export function PersonalMenu({ data = {} }: { data?: PersonalData }) {
  const s = useSettings();
  const ready = useUpdate((u) => (u.now?.step === "ready" ? u.now.version : null));
  const name = s.userName.trim();
  const zoom = Math.round((data.host ? (s.zoom[data.host] ?? 1) : 1) * 100);
  const step = (cmd: string) => sendAction("settings", cmd, undefined, true);
  return (
    <div className="pp pm">
      <div className="pm-h">
        <button type="button" className="pm-me" title="Change your name" onClick={() => go("page.settings", "general")}>
          <i aria-hidden="true">{name ? [...name][0].toUpperCase() : <Icon name="user" />}</i>
          <span><b>{name || "Add your name"}</b><small>{data.guarded ? "Protected by a password" : "No password set"}</small></span>
        </button>
        <button type="button" className="btn" onClick={() => (data.guarded ? go("lock.now") : go("page.settings", "security"))}>
          <Icon name="lock" /> {data.guarded ? "Lock" : "Set password"}
        </button>
      </div>
      {ready && (
        <div className="pm-u">
          <span><b>Threadix {ready} is ready</b><small>Your tabs come back after the restart</small></span>
          <button type="button" className="btn pri" onClick={() => go("update.restart")}>Restart</button>
        </div>
      )}
      <div className="scroll">
        <div className="pm-g">
          <Big icon="plus" label="New tab" cmd="tab.new" />
          <Big icon="eyeOff" label="Private tab" cmd="tab.private" />
          <Big icon="split" label="AI panes" cmd="ws.open" />
          <Big icon="undo" label="Reopen tab" cmd="tab.reopen" disabled={!data.closed} />
        </div>
        {data.host && (
          <section aria-label="This page">
            <h2>This page</h2>
            <div className="bgroup fill">
              <button type="button" className="btn" aria-label="Zoom out" title={tip("Zoom out", "zoom.out")} disabled={data.private} onClick={() => step("zoom.out")}><Icon name="min" /></button>
              <button type="button" className="btn" aria-label={`Zoom is ${zoom}%. Reset it`} title={tip("Reset zoom", "zoom.reset")} disabled={data.private} onClick={() => step("zoom.reset")}>{zoom}%</button>
              <button type="button" className="btn" aria-label="Zoom in" title={tip("Zoom in", "zoom.in")} disabled={data.private} onClick={() => step("zoom.in")}><Icon name="plus" /></button>
              <button type="button" className="btn" aria-label="Find in page" title={tip("Find in page", "page.find")} onClick={() => go("page.find")}><Icon name="search" /></button>
              <button type="button" className="btn" aria-label="Print" title={tip("Print", "print")} onClick={() => go("print")}><Icon name="print" /></button>
              <button type="button" className="btn" aria-label="Full screen" title={tip("Full screen", "page.fullscreen")} onClick={() => go("page.fullscreen")}><Icon name="expand" /></button>
            </div>
          </section>
        )}
        <section aria-label="Your things">
          <h2>Your things</h2>
          <Menu label="Your things" part>
            <MenuItem icon="star" cmd="page.bookmarks" onClick={() => go("page.bookmarks")}>Bookmarks</MenuItem>
            <MenuItem icon="history" cmd="page.history" onClick={() => go("page.history")}>History</MenuItem>
            <MenuItem icon="download" cmd="page.downloads" onClick={() => go("page.downloads")}>Downloads</MenuItem>
            <MenuItem icon="puzzle" cmd="page.extensions" onClick={() => go("page.extensions")}>Extensions</MenuItem>
          </Menu>
        </section>
        <section aria-label="Quick settings">
          <h2>Quick settings</h2>
          <div className="pm-g two">
            <Tile icon="shield" label="Block trackers" on={s.blockTrackers} onChange={(v) => patchSettings({ blockTrackers: v })} />
            <Tile icon="split" label="Sync scrolling" on={s.syncScroll} onChange={(v) => patchSettings({ syncScroll: v })} />
            <Tile icon="star" label="Bookmarks" on={s.bookmarksBar} onChange={(v) => patchSettings({ bookmarksBar: v })} />
            <Tile icon="rows" label="Compact" on={s.density === "compact"} onChange={(v) => patchSettings({ density: v ? "compact" : "comfortable" })} />
          </div>
          <Segmented fill label="Theme" value={s.theme} onChange={(v) => patchSettings({ theme: v })} options={[{ value: "oled", label: "OLED" }, { value: "dim", label: "Dim" }, { value: "light", label: "Light" }]} />
          <div className="pm-ac"><span>Accent</span><Swatches value={s.accent} onChange={(c) => patchSettings({ accent: c })} /></div>
        </section>
      </div>
      <div className="ft">
        <div className="bgroup fill">
          <button type="button" className="btn" title={tip("Settings", "page.settings")} onClick={() => go("page.settings")}><Icon name="gear" /> Settings</button>
          <button type="button" className="btn" onClick={() => go("page.overview")}><Icon name="grid" /> Overview</button>
          <button type="button" className="btn" onClick={() => void call("win_close")}><Icon name="exit" /> Exit</button>
        </div>
      </div>
    </div>
  );
}
