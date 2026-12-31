import { useState } from "react";
import { DialogView } from "./DialogView";
import type { PageDialog } from "../state/pagedialog";
import type { MenuRow } from "../state/pagemenu";
import { call } from "../lib/tauri";
import { TabCard } from "../components/TabCard";
import { DownloadRow } from "../components/DownloadRow";
import { Row, Segmented, Swatches, Toggle } from "../components/Controls";
import { Icon } from "../components/Icon";
import { sendAction, type OverlayView } from "../state/overlay";
import { useDownloads } from "../state/downloads";
import { patchSettings, useSettings } from "../state/settings";

/** Popout bodies — one-to-one with the Downloads / Settings popout mockups. */
function DownloadsPopout() {
  const items = useDownloads((s) => s.items).slice(0, 5);
  return (
    <div className="pp">
      <div className="hd">
        Downloads
        <button className="lk a" onClick={() => sendAction("downloads", "page.downloads")}>
          Show all <Icon name="arrowRight" />
        </button>
      </div>
      <div className="scroll">
        {items.length === 0 ? (
          <div className="empty">
            <div className="glyph"><Icon name="download" /></div>
            <b>No downloads yet</b>
            Files you download will appear here.
          </div>
        ) : (
          items.map((d) => (
            <DownloadRow
              key={d.id}
              d={d}
              compact
              onReveal={() => void call("download_reveal", { id: d.id }).catch(() => call("downloads_open_folder"))}
              onRetry={() => sendAction("downloads", "download.retry", d.url)}
              // The pop-up has no message area, so a refused program is shown in its folder instead.
              onOpen={() => call("download_open", { id: d.id }).catch(() => call("download_reveal", { id: d.id })).catch(() => call("downloads_open_folder"))}
            />
          ))
        )}
      </div>
      <div className="ft">
        <button className="lk" onClick={() => call("downloads_open_folder")}>
          <Icon name="folder" /> Open folder
        </button>
        <button className="lk" onClick={() => call("downloads_clear")} disabled={useDownloads.getState().items.every((d) => d.state === "progress")}>
          Clear all
        </button>
      </div>
    </div>
  );
}

function SettingsPopout() {
  const s = useSettings();
  return (
    <div className="pp">
      <div className="hd">
        <span>Settings</span>
        <button className="ib" title="Close" aria-label="Close" onClick={() => call("overlay_close")}>
          <Icon name="close" />
        </button>
      </div>
      <div className="card inset">
        <Row title="Theme">
          <Segmented label="Theme" value={s.theme} onChange={(v) => patchSettings({ theme: v })} options={[{ value: "oled", label: "OLED" }, { value: "dim", label: "Dim" }, { value: "light", label: "Light" }]} />
        </Row>
        <Row title="Accent">
          <Swatches value={s.accent} onChange={(c) => patchSettings({ accent: c })} />
        </Row>
        <Row title="Block trackers">
          <Toggle label="Block trackers" on={s.blockTrackers} onChange={(v) => patchSettings({ blockTrackers: v })} />
        </Row>
        <Row title="Sync scrolling">
          <Toggle label="Sync scrolling" on={s.syncScroll} onChange={(v) => patchSettings({ syncScroll: v })} />
        </Row>
      </div>
      <div className="ft">
        <button className="lk" onClick={() => sendAction("settings", "page.overview")}>Overview</button>
        <button className="lk" onClick={() => sendAction("settings", "page.history")}>History</button>
        <button className="lk" onClick={() => sendAction("settings", "tab.private")}>Private tab</button>
        <button className="lk a" onClick={() => sendAction("settings", "page.settings")}>
          All settings <Icon name="arrowRight" />
        </button>
      </div>
    </div>
  );
}

function TabMenu({ data }: { data: { id: string; pinned?: boolean; muted?: boolean; web: boolean; closed?: boolean } }) {
  const items = [
    ["tab.newRight", "New tab to the right"],
    ...(data.web ? [["tab.reload", "Reload"]] : []),
    ["tab.duplicate", "Duplicate tab"],
    ["tab.pin", data.pinned ? "Unpin tab" : "Pin tab"],
    ...(data.web ? [["tab.mute", data.muted ? "Unmute tab" : "Mute tab"]] : []),
    ...(data.web ? [["tab.copy", "Copy address"]] : []),
    ["tab.close", "Close tab"],
    ["tab.closeOthers", "Close other tabs"],
    ["tab.closeRight", "Close tabs to the right"],
    ["tab.closeLeft", "Close tabs to the left"],
    ["tab.reopen", "Reopen closed tab"],
  ];
  return (
    <div className="pp">
      <div className="mn" role="menu">
        {items.map(([action, label]) => (
          <button key={action} className="mi" role="menuitem" disabled={action === "tab.reopen" && !data.closed} onClick={() => sendAction("menu", action, data.id)}>
            <span>{label}</span>
          </button>
        ))}
      </div>
    </div>
  );
}

function BookmarkMenu({ data }: { data: { id: string; url: string; title: string; folder?: string; folders?: string[] } }) {
  const [folder, setFolder] = useState(data.folder ?? "");
  return (
    <div className="pp">
      <div className="mn" role="menu">
        <button className="mi" role="menuitem" onClick={() => sendAction("bookmark", "open-url", data.url)}>
          <Icon name="external" /> <span>Open in new tab</span>
        </button>
        <button className="mi" role="menuitem" onClick={() => sendAction("bookmark", "ws.add", data.url)}>
          <Icon name="split" /> <span>Add to AI workstation</span>
        </button>
        <button className="mi" role="menuitem" onClick={() => sendAction("bookmark", "page.bookmarks")}>
          <Icon name="gear" /> <span>Edit bookmarks…</span>
        </button>
        <button className="mi danger" role="menuitem" onClick={() => sendAction("bookmark", "bookmark.remove", data.id)}>
          <Icon name="trash" /> <span>Remove bookmark</span>
        </button>
        <input
          className="field"
          aria-label="Folder"
          placeholder="Folder (Enter to move)"
          list="bm-move"
          value={folder}
          onChange={(e) => setFolder(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && sendAction("bookmark", "bookmark.folder", { id: data.id, folder: folder.trim() })}
        />
        <datalist id="bm-move">
          {data.folders?.map((f) => <option key={f} value={f} />)}
        </datalist>
      </div>
    </div>
  );
}

function ProfilesMenu({ data }: { data: { profiles: { id: string; name: string }[]; active?: string } }) {
  const go = (view: string) => sendAction("profiles", "profile.view", view);
  return (
    <div className="pp">
      <div className="mn ctx" role="menu" aria-label="Profiles and sessions">
        <div className="mn-h">Profiles</div>
        {data.profiles.map((p, i) => (
          <button key={p.id} autoFocus={i === 0} className="mi" role="menuitemradio" aria-checked={p.id === data.active} onClick={() => sendAction("profiles", "profile.switch", p.id)}>
            <Icon name={p.id === data.active ? "check" : "folder"} /> <span>{p.name}</span>
          </button>
        ))}
        <hr />
        <button className="mi" role="menuitem" onClick={() => go("add")}><Icon name="plus" /> <span>Add session…</span></button>
        <button className="mi" role="menuitem" onClick={() => go("new")}><Icon name="folder" /> <span>New profile…</span></button>
        <button className="mi" role="menuitem" onClick={() => go("rename")}><Icon name="gear" /> <span>Rename profile…</span></button>
        <button className="mi" role="menuitem" disabled={data.profiles.length < 2} onClick={() => go("delete")}><Icon name="trash" /> <span>Delete profile…</span></button>
      </div>
    </div>
  );
}

function ExtensionsMenu({ data }: { data: { name: string; title: string; icon: string | null }[] }) {
  return (
    <div className="pp">
      <div className="mn ctx" role="menu" aria-label="Extensions">
        {data.map((x, i) => (
          <button key={x.name} autoFocus={i === 0} className="mi" role="menuitem" onClick={() => sendAction("extensions", "extension.open", x.name)}>
            {x.icon ? <img className="mi-img" src={x.icon} alt="" /> : <Icon name="puzzle" />} <span>{x.title}</span>
          </button>
        ))}
        <hr />
        <button className="mi" role="menuitem" onClick={() => sendAction("extensions", "page.extensions")}><Icon name="gear" /> <span>Manage extensions</span></button>
      </div>
    </div>
  );
}

export function OverlayContent({ view, payload }: { view: OverlayView; payload?: { data?: any } }) {
  switch (view) {
    case "downloads":
      return <DownloadsPopout />;
    case "settings":
      return <SettingsPopout />;
    case "menu":
      return <TabMenu data={payload?.data} />;
    case "dialog": {
      const d = payload?.data as PageDialog;
      return <DialogView key={d.id} d={d} />;
    }
    case "context":
      return (
        <div className="pp">
          <div className="mn ctx" role="menu">
            {(payload?.data as MenuRow[]).map((row, i) =>
              row.sep ? (
                <hr key={i} />
              ) : (
                <button key={i} autoFocus={i === 0} className="mi" role="menuitem" disabled={!row.enabled} onClick={() => sendAction("context", "ctx.pick", row.pick)}>
                  <span>{row.label}</span>
                </button>
              ),
            )}
          </div>
        </div>
      );
    case "profiles":
      return <ProfilesMenu data={payload?.data} />;
    case "extensions":
      return <ExtensionsMenu data={payload?.data} />;
    case "tabcard":
      return <TabCard {...payload?.data} />;
    case "bookmark":
      return <BookmarkMenu data={payload?.data} />;
    default:
      return null;
  }
}
