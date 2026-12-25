import { openOverlay } from "../state/overlay";
import { useSettings } from "../state/settings";
import { useApp } from "../state/store";
import type { Bookmark } from "../types";
import { Favicon } from "./Favicon";

/** A folder this small starts open. */
const OPEN_UP_TO = 12;

function Item({ b }: { b: Bookmark }) {
  const app = useApp.getState();
  return (
    <button
      title={`${b.title}\n${b.url}`}
      onClick={(e) => (e.ctrlKey ? app.openUrl(b.url, { newTab: true }) : app.go(b.url, true))}
      onAuxClick={(e) => e.button === 1 && app.openUrl(b.url, { newTab: true })}
      onContextMenu={(e) => {
        e.preventDefault();
        const folders = [...new Set(app.bookmarks.flatMap((x) => (x.folder ? [x.folder] : [])))];
        void openOverlay("bookmark", e.currentTarget, { rows: 5, seps: 0, data: { id: b.id, url: b.url, title: b.title, folder: b.folder ?? "", folders } });
      }}
    >
      <Favicon key={b.icon ?? ""} src={b.icon} color={b.color} letter={b.title} size={16} />
      <span>{b.title}</span>
    </button>
  );
}

/** Your bookmarks under the New Tab widgets, grouped by folder. Hide them with Ctrl+Shift+B. */
export function BookmarkRow() {
  const on = useSettings((s) => s.bookmarksBar);
  const items = useApp((s) => s.bookmarks);
  if (!on || !items.length) return null;
  const folders = [...new Set(items.flatMap((b) => (b.folder ? [b.folder] : [])))];
  return (
    <div className="bms" role="group" aria-label="Bookmarks">
      <div className="bmrow">
        {items.filter((b) => !b.folder).map((b) => (
          <Item key={b.id} b={b} />
        ))}
      </div>
      {folders.map((folder) => {
        const inside = items.filter((b) => b.folder === folder);
        return (
          <details key={folder} className="bmf" open={inside.length <= OPEN_UP_TO}>
            <summary>
              {folder} <em>{inside.length}</em>
            </summary>
            <div className="bmrow">
              {inside.map((b) => (
                <Item key={b.id} b={b} />
              ))}
            </div>
          </details>
        );
      })}
    </div>
  );
}
