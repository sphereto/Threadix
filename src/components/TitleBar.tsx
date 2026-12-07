import { memo, useCallback, useEffect, useRef, useState } from "react";
import { call } from "../lib/tauri";
import { useApp } from "../state/store";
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
  listRef: React.RefObject<HTMLDivElement>;
}) {
  const activate = useApp((s) => s.activate);
  const closeTab = useApp((s) => s.closeTab);
  const moveTab = useApp((s) => s.moveTab);
  const elRef = useRef<HTMLDivElement>(null);
  const drag = useRef<{ x0: number; rects: DOMRect[]; from: number; to: number; active: boolean; pid: number } | null>(null);
  const [dragging, setDragging] = useState(false);
  const justDragged = useRef(false);

  const onPointerDown = (e: React.PointerEvent) => {
    if (e.button !== 0 || (e.target as HTMLElement).closest(".tab-x")) return;
    const list = listRef.current;
    if (!list) return;
    const rects = [...list.querySelectorAll<HTMLElement>(".tab")].map((n) => n.getBoundingClientRect());
    drag.current = { x0: e.clientX, rects, from: index, to: index, active: false, pid: e.pointerId };
    elRef.current?.setPointerCapture(e.pointerId);
  };

  const onPointerMove = (e: React.PointerEvent) => {
    const d = drag.current;
    if (!d || !elRef.current) return;
    const dx = e.clientX - d.x0;
    if (!d.active) {
      if (Math.abs(dx) < 5) return;
      d.active = true;
      setDragging(true);
    }
    // where is the dragged tab's centre relative to the original slots?
    const centre = d.rects[d.from].left + d.rects[d.from].width / 2 + dx;
    let to = d.rects.findIndex((r) => centre < r.left + r.width / 2);
    if (to < 0) to = d.rects.length - 1;
    if (to !== d.to) {
      d.to = to;
      moveTab(tab.id, to);
    }
    // keep the tab under the pointer even though its DOM slot changed
    const slotShift = d.rects[d.to].left - d.rects[d.from].left;
    elRef.current.style.transform = `translateX(${dx - slotShift}px)`;
  };

  const end = (e: React.PointerEvent) => {
    const d = drag.current;
    drag.current = null;
    if (!d) return;
    try {
      elRef.current?.releasePointerCapture(d.pid);
    } catch {
      /* already released */
    }
    if (d.active) {
      justDragged.current = true;
      setTimeout(() => (justDragged.current = false), 0);
      if (elRef.current) elRef.current.style.transform = "";
      setDragging(false);
    }
    void e;
  };

  const kind = tab.kind;
  return (
    <div
      ref={elRef}
      role="tab"
      aria-selected={active}
      tabIndex={active ? 0 : -1}
      className={`tab${active ? " on" : ""}${dragging ? " dragging" : ""}`}
      title={tab.title}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={end}
      onPointerCancel={end}
      onClick={() => !justDragged.current && activate(tab.id)}
      onAuxClick={(e) => {
        if (e.button === 1) {
          e.preventDefault();
          closeTab(tab.id);
        }
      }}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") activate(tab.id);
        else if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
          e.preventDefault();
          useApp.getState().cycle(e.key === "ArrowRight" ? 1 : -1);
          requestAnimationFrame(() => listRef.current?.querySelector<HTMLElement>(".tab.on")?.focus());
        } else if (e.key === "Delete") closeTab(tab.id);
      }}
    >
      {tab.loading ? (
        <i className="spin" role="status" aria-label="Loading" />
      ) : kind === "workstation" ? (
        <i className="fv ws-ico" aria-hidden="true"><b /><b /><b /></i>
      ) : kind === "web" ? (
        <Favicon src={tab.favicon} />
      ) : (
        <Favicon accent />
      )}
      <span>{tab.title || "New Tab"}</span>
      <button
        className="tab-x"
        tabIndex={-1}
        aria-label={`Close ${tab.title}`}
        title="Close tab"
        onClick={(e) => {
          e.stopPropagation();
          closeTab(tab.id);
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
            <TabItem key={t.id} tab={t} index={i} active={t.id === activeId} listRef={listRef} />
          ))}
        </div>
        <button className="ib" title="New tab" aria-label="New tab" onClick={() => newTab()}>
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
