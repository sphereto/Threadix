import { openOverlay } from "../state/overlay";
import { useSettings } from "../state/settings";
import { useApp } from "../state/store";
import { Favicon } from "./Favicon";

/** Your bookmarks, as a row under the New Tab widgets. Hide it with Ctrl+Shift+B. */
export function BookmarkRow() {
  const on = useSettings((s) => s.bookmarksBar);
  const items = useApp((s) => s.bookmarks);
  if (!on || !items.length) return null;
  const folders = [...new Set(items.flatMap((b) => (b.folder ? [b.folder] : [])))];
  const app = useApp.getState();
  return (
    <div className="bmrow" role="toolbar" aria-label="Bookmarks">
      {folders.map((folder) => (
        // a native list, so it also draws above everything else
        <select key={folder} aria-label={`Folder ${folder}`} value="" onChange={(e) => app.go(e.target.value, true)}>
          <option value="" disabled>
            {folder}
          </option>
          {items.filter((b) => b.folder === folder).map((b) => (
            <option key={b.id} value={b.url}>
              {b.title}
            </option>
          ))}
        </select>
      ))}
      {items.filter((b) => !b.folder).map((b) => (
        <button
          key={b.id}
          title={b.url}
          onClick={(e) => (e.ctrlKey ? app.openUrl(b.url, { newTab: true }) : app.go(b.url, true))}
          onAuxClick={(e) => e.button === 1 && app.openUrl(b.url, { newTab: true })}
          onContextMenu={(e) => {
            e.preventDefault();
            void openOverlay("bookmark", e.currentTarget, { rows: 3, data: b });
          }}
        >
          <Favicon color={b.color} letter={b.title} size={16} />
          {b.title}
        </button>
      ))}
    </div>
  );
}
