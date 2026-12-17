import { isPrivate } from "../lib/private";
import { openOverlay } from "../state/overlay";
import { memo, useCallback, useEffect, useRef, useState } from "react";
import { useReorder } from "../features/panes/useReorder";
import { call } from "../lib/tauri";
import { inSessions, useApp } from "../state/store";
import { Favicon } from "./Favicon";
import { Icon } from "./Icon";
import type { Tab } from "../types";

const TabItem = memo(function TabItem({
  tab,
  active,
  index,
  listRef,
}: {
  tab: Tab;
  active: boolean;
  index: number;
  listRef: React.RefObject<HTMLDivElement | null>;
}) {
  const activate = useApp((s) => s.activate);
  const closeTab = useApp((s) => s.closeTab);
  const { elRef, dragging, wasDrag, bind } = useReorder<HTMLDivElement>({
    index,
    listRef,
    selector: ".tab",
    ignore: ".tab-x",
    onMove: (to) => useApp.getState().moveTab(tab.id, to),
    onEnd: (from, moved) => moved && void useApp.getState().commitTabMove(tab.id, from),
  });

  const kind = tab.kind;
  return (
    <div
      ref={elRef}
      role="tab"
      aria-selected={active}
      tabIndex={active ? 0 : -1}
      className={`tab${active ? " on" : ""}${dragging ? " dragging" : ""}${tab.pinned ? " pinned" : ""}${isPrivate(tab.id) ? " private" : ""}`}
      title={tab.title}
      {...bind}
      onContextMenu={(e) => {
        e.preventDefault();
        const web = tab.kind === "web";
        void openOverlay("menu", e.currentTarget, { rows: web ? 6 : 5, data: { id: tab.id, pinned: tab.pinned, muted: tab.muted, web } });
      }}
      onClick={() => !wasDrag() && activate(tab.id)}
      onAuxClick={(e) => {
        if (e.button === 1) {
          e.preventDefault();
          void closeTab(tab.id);
        }
      }}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") activate(tab.id);
        else if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
          e.preventDefault();
          useApp.getState().cycle(e.key === "ArrowRight" ? 1 : -1);
          requestAnimationFrame(() => listRef.current?.querySelector<HTMLElement>(".tab.on")?.focus());
        } else if (e.key === "Delete") void closeTab(tab.id);
      }}
    >
      {tab.loading ? <i className="spin" role="status" aria-label="Loading" /> : kind === "web" ? <Favicon src={tab.favicon} /> : <Favicon accent />}
      {isPrivate(tab.id) && <em role="img" aria-label="Private">🕶</em>}
      <span>{tab.title || "New Tab"}</span>
      {tab.muted && <em role="img" aria-label="Muted">🔇</em>}
      <button
        className="tab-x"
        tabIndex={-1}
        aria-label={`Close ${tab.title}`}
        title="Close tab"
        onClick={(e) => {
          e.stopPropagation();
          void closeTab(tab.id);
        }}
      >
        <Icon name="close" />
      </button>
    </div>
  );
});

export function TitleBar() {
  const tabs = useApp((s) => s.tabs);
  const activeId = useApp((s) => s.activeId);
  // no tab is "current" while sessions are shown, so any of them can be clicked to go back
  const away = useApp(inSessions);
  const newTab = useApp((s) => s.newTab);
  const listRef = useRef<HTMLDivElement>(null);
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    void call<boolean>("win_is_maximized").then((m) => setMaximized(!!m));
  }, []);
  const toggleMax = useCallback(async () => setMaximized(!!(await call<boolean>("win_toggle_maximize"))), []);

  return (
    <div className="bar" data-tauri-drag-region>
      <div className="brand" data-tauri-drag-region>
        <i />
        <span>Threadix</span>
      </div>
      <div className="tabs" data-tauri-drag-region role="tablist" aria-label="Tabs">
        <div className="tab-list" ref={listRef}>
          {tabs.map((t, i) => (
            <TabItem key={t.id} tab={t} index={i} active={!away && t.id === activeId} listRef={listRef} />
          ))}
        </div>
        <button className="ib" title="New tab" aria-label="New tab" onClick={() => void newTab()}>
          <Icon name="plus" />
        </button>
        <div className="drag-fill" data-tauri-drag-region />
      </div>
      <div className="wc">
          <button className="ib" title="Minimize" aria-label="Minimize" onClick={() => call("win_minimize")}>
            <Icon name="min" />
          </button>
          <button className="ib" title={maximized ? "Restore" : "Maximize"} aria-label={maximized ? "Restore" : "Maximize"} onClick={toggleMax}>
            <Icon name={maximized ? "restore" : "max"} />
          </button>
          <button className="ib close" title="Close" aria-label="Close window" onClick={() => call("win_close")}>
            <Icon name="close" />
          </button>
      </div>
    </div>
  );
}
