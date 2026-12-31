import { Fragment, useState } from "react";
import { Menu, MenuItem } from "../components/Menu";
import { PersonalMenu, type PersonalData } from "./PersonalMenu";
import { DialogView } from "./DialogView";
import type { PageDialog } from "../state/pagedialog";
import type { MenuRow } from "../state/pagemenu";
import { call } from "../lib/tauri";
import { TabCard } from "../components/TabCard";
import { DownloadRow } from "../components/DownloadRow";
import { Icon, type IconName } from "../components/Icon";
import { sendAction, type OverlayView } from "../state/overlay";
import { useDownloads } from "../state/downloads";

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
        <div className="bgroup fill">
          <button className="btn" onClick={() => call("downloads_open_folder")}><Icon name="folder" /> Open folder</button>
          <button className="btn" onClick={() => call("downloads_clear")} disabled={useDownloads.getState().items.every((d) => d.state === "progress")}><Icon name="close" /> Clear list</button>
        </div>
      </div>
    </div>
  );
}

type TabItem = [action: string, label: string, icon: IconName, cmd?: string];

function TabMenu({ data }: { data: { id: string; pinned?: boolean; muted?: boolean; web: boolean; closed?: boolean } }) {
  const groups: TabItem[][] = [
    [
      ["tab.newRight", "New tab to the right", "plus"],
      ...(data.web ? ([["tab.reload", "Reload", "reload", "nav.reload"]] as TabItem[]) : []),
      ["tab.duplicate", "Duplicate tab", "duplicate"],
      ["tab.pin", data.pinned ? "Unpin tab" : "Pin tab", "pin"],
      ...(data.web ? ([["tab.mute", data.muted ? "Unmute tab" : "Mute tab", data.muted ? "sound" : "mute"], ["tab.copy", "Copy address", "copy"]] as TabItem[]) : []),
    ],
    [
      ["tab.close", "Close tab", "close", "tab.close"],
      ["tab.closeOthers", "Close other tabs", "restore"],
      ["tab.closeRight", "Close tabs to the right", "toRight"],
      ["tab.closeLeft", "Close tabs to the left", "toLeft"],
    ],
    [["tab.reopen", "Reopen closed tab", "undo", "tab.reopen"]],
  ];
  return (
    <div className="pp">
      <Menu label="Tab">
        {groups.map((items, i) => (
          <Fragment key={i}>
            {i > 0 && <hr />}
            {items.map(([action, label, icon, cmd]) => (
              <MenuItem key={action} icon={icon} cmd={cmd} disabled={action === "tab.reopen" && !data.closed} onClick={() => sendAction("menu", action, data.id)}>{label}</MenuItem>
            ))}
          </Fragment>
        ))}
      </Menu>
    </div>
  );
}

function BookmarkMenu({ data }: { data: { id: string; url: string; title: string; folder?: string; folders?: string[] } }) {
  const [folder, setFolder] = useState(data.folder ?? "");
  return (
    <div className="pp">
      <Menu label={data.title}>
        <MenuItem icon="external" onClick={() => sendAction("bookmark", "open-url", data.url)}>Open in new tab</MenuItem>
        <MenuItem icon="split" onClick={() => sendAction("bookmark", "ws.add", data.url)}>Add to AI workstation</MenuItem>
        <hr />
        <MenuItem icon="pencil" cmd="page.bookmarks" onClick={() => sendAction("bookmark", "page.bookmarks")}>Edit bookmarks…</MenuItem>
        <MenuItem icon="trash" danger onClick={() => sendAction("bookmark", "bookmark.remove", data.id)}>Remove bookmark</MenuItem>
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
      </Menu>
    </div>
  );
}

function ProfilesMenu({ data }: { data: { profiles: { id: string; name: string }[]; active?: string } }) {
  const go = (view: string) => sendAction("profiles", "profile.view", view);
  return (
    <div className="pp">
      <Menu label="Profiles and sessions">
        <div className="mn-h">Profiles</div>
        {data.profiles.map((p) => (
          <MenuItem key={p.id} icon={p.id === data.active ? "check" : "folder"} checked={p.id === data.active} onClick={() => sendAction("profiles", "profile.switch", p.id)}>{p.name}</MenuItem>
        ))}
        <hr />
        <MenuItem icon="plus" onClick={() => go("add")}>Add session…</MenuItem>
        <MenuItem icon="folder" onClick={() => go("new")}>New profile…</MenuItem>
        <MenuItem icon="pencil" onClick={() => go("rename")}>Rename profile…</MenuItem>
        <MenuItem icon="trash" disabled={data.profiles.length < 2} onClick={() => go("delete")}>Delete profile…</MenuItem>
      </Menu>
    </div>
  );
}

function ExtensionsMenu({ data }: { data: { name: string; title: string; icon: string | null }[] }) {
  return (
    <div className="pp">
      <Menu label="Extensions">
        {data.map((x) => (
          <MenuItem key={x.name} icon="puzzle" image={x.icon} onClick={() => sendAction("extensions", "extension.open", x.name)}>{x.title}</MenuItem>
        ))}
        <hr />
        <MenuItem icon="gear" onClick={() => sendAction("extensions", "page.extensions")}>Manage extensions</MenuItem>
      </Menu>
    </div>
  );
}

export function OverlayContent({ view, payload }: { view: OverlayView; payload?: { data?: any } }) {
  switch (view) {
    case "downloads":
      return <DownloadsPopout />;
    case "settings":
      return <PersonalMenu data={payload?.data as PersonalData | undefined} />;
    case "menu":
      return <TabMenu data={payload?.data} />;
    case "dialog": {
      const d = payload?.data as PageDialog;
      return <DialogView key={d.id} d={d} />;
    }
    case "context":
      return (
        <div className="pp">
          <Menu label="Page">
            {(payload?.data as MenuRow[]).map((row, i) =>
              row.sep ? <hr key={i} /> : <MenuItem key={i} icon={row.icon} keys={row.keys} disabled={!row.enabled} onClick={() => sendAction("context", "ctx.pick", row.pick)}>{row.label}</MenuItem>,
            )}
          </Menu>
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
