import { openOverlay } from "../state/overlay";
import { useSettings } from "../state/settings";
import { useApp } from "../state/store";

export function BookmarksBar() {
  const on = useSettings((s) => s.bookmarksBar);
  const items = useApp((s) => s.bookmarks);
  if (!on || !items.length) return null;
  return (
    <div className="bmbar" role="toolbar" aria-label="Bookmarks">
      {items.map((b) => (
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
