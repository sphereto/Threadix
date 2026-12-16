import { openOverlay } from "../state/overlay";
import { useSettings } from "../state/settings";
import { useApp } from "../state/store";

export function BookmarksBar() {
  const on = useSettings((s) => s.bookmarksBar);
  const items = useApp((s) => s.bookmarks);
  if (!on || !items.length) return null;
  return (
    <div className="bmbar" role="toolbar" aria-label="Bookmarks">
      {[...new Set(items.flatMap((b) => (b.folder ? [b.folder] : [])))].map((folder) => (
        // a native list, because it draws above the page where the interface's own menus cannot
        <select key={folder} aria-label={`Folder ${folder}`} value="" onChange={(e) => useApp.getState().go(e.target.value, true)}>
          <option value="" disabled>
            📁 {folder}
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
          onClick={(e) => (e.ctrlKey ? useApp.getState().openUrl(b.url, { newTab: true }) : useApp.getState().go(b.url, true))}
          onAuxClick={(e) => e.button === 1 && useApp.getState().openUrl(b.url, { newTab: true })}
          onContextMenu={(e) => {
            e.preventDefault();
            void openOverlay("bookmark", e.currentTarget, { rows: 3, data: b });
          }}
        >
          {b.title}
        </button>
      ))}
    </div>
  );
}
