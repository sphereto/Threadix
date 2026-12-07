import { useRef } from "react";
import { hostOf } from "../lib/url";
import { providerForUrl } from "../lib/providers";
import { useApp } from "../state/store";
import { useDownloads, activeDownloads } from "../state/downloads";
import { openOverlay, useOverlay } from "../state/overlay";
import { Favicon } from "./Favicon";
import { Icon } from "./Icon";
import { Omnibox } from "./Omnibox";
import type { Bookmark } from "../types";

function Chip({ b }: { b: Bookmark }) {
  const tab = useApp((s) => s.tabs.find((t) => t.id === s.activeId) ?? s.tabs[0]);
  const ref = useRef<HTMLButtonElement>(null);
  const on = tab.kind === "web" && hostOf(tab.url) === hostOf(b.url);

  const click = (e: React.MouseEvent) => {
    const s = useApp.getState();
    const p = providerForUrl(b.url);
    // inside the AI workstation a provider chip adds that assistant as a pane
    if (tab.kind === "workstation" && p) {
      const has = tab.ws?.panes.some((x) => x.provider === p.id);
      if (!has) s.addPane(tab.id, p.id);
      return;
    }
    s.openUrl(b.url, { newTab: e.ctrlKey || e.metaKey || e.shiftKey });
  };

  return (
    <button
      ref={ref}
      className={`chip${on ? " on" : ""}`}
      title={b.title}
      onClick={click}
      onAuxClick={(e) => e.button === 1 && useApp.getState().openUrl(b.url, { newTab: true, background: true })}
      onContextMenu={(e) => {
        e.preventDefault();
        void openOverlay("bookmark", ref.current!, { rows: 3, seps: 0, data: { id: b.id, url: b.url, title: b.title } });
      }}
    >
      <Favicon accent={on && !tab.favicon} src={on ? tab.favicon : undefined} />
      <span>{b.title}</span>
    </button>
  );
}

export function Toolbar() {
  const bookmarks = useApp((s) => s.bookmarks);
  const loading = useApp((s) => (s.tabs.find((t) => t.id === s.activeId) ?? s.tabs[0]).loading);
  const downloads = useDownloads((s) => s.items);
  const open = useOverlay((s) => s.open);
  const dlRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLButtonElement>(null);
  const busy = activeDownloads(downloads).length > 0;

  return (
    <nav className="nav" aria-label="Browser toolbar">
      {bookmarks.map((b) => (
        <Chip key={b.id} b={b} />
      ))}
      <Omnibox />
      <button
        ref={dlRef}
        className={`ib dl-btn${busy ? " busy" : ""}`}
        title="Downloads (Ctrl+J)"
        aria-label="Downloads"
        aria-expanded={open === "downloads"}
        style={open === "downloads" ? { background: "var(--s3)", color: "var(--tx)" } : undefined}
        onClick={() => void openOverlay("downloads", dlRef.current!)}
      >
        <Icon name="download" />
        {busy && <span className="dot" />}
      </button>
      <button
        ref={menuRef}
        className="ib"
        title="Menu"
        aria-label="Menu"
        aria-expanded={open === "settings"}
        style={open === "settings" ? { background: "var(--s3)", color: "var(--tx)" } : undefined}
        onClick={() => void openOverlay("settings", menuRef.current!)}
      >
        <Icon name="dots" />
      </button>
      {loading && (
        <div className="load" aria-hidden="true">
          <i />
        </div>
      )}
    </nav>
  );
}
