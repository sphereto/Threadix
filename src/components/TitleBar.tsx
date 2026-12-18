import { forwardRef, memo, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { AnimatePresence, m, useIsPresent } from "motion/react";
import { isPrivate } from "../lib/private";
import { enter, leave, spring } from "../lib/motion";
import { openOverlay } from "../state/overlay";
import { useReorder } from "../features/panes/useReorder";
import { call } from "../lib/tauri";
import { inSessions, useApp } from "../state/store";
import { Favicon } from "./Favicon";
import { Icon } from "./Icon";
import type { Tab } from "../types";

/** Past this many tabs the strip stops animating tabs coming and going: they are tiny, and every extra tab costs time on every switch. */
const RICH_TABS = 24;

const TabItem = memo(forwardRef<HTMLDivElement, {
  tab: Tab;
  index: number;
  listRef: React.RefObject<HTMLDivElement | null>;
  /** true only while tabs are being added, removed or reordered; measuring every tab on every switch would be wasted work */
  animateLayout: boolean;
  /** false: a plain element with no enter/exit/glide (many tabs) */
  rich: boolean;
}>(function TabItem({ tab, index, listRef, animateLayout, rich }, forwardedRef) {
  const present = useIsPresent();
  const Root = (rich ? m.div : "div") as typeof m.div;
  // no tab is "current" while sessions are shown, so any of them can be clicked to go back
  const active = useApp((s) => !inSessions(s) && s.activeId === tab.id);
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
    <Root
      ref={(node: HTMLDivElement | null) => {
        (elRef as React.MutableRefObject<HTMLDivElement | null>).current = node;
        if (typeof forwardedRef === "function") forwardedRef(node);
        else if (forwardedRef) forwardedRef.current = node;
      }}
      {...(rich
        ? {
            // neighbours glide when a tab appears, leaves or is dragged past them; the dragged tab follows the pointer instead
            layout: !dragging && animateLayout ? ("position" as const) : false,
            initial: { opacity: 0, y: 6 },
            animate: { opacity: 1, y: 0, transition: { ...spring, opacity: enter } },
            exit: { opacity: 0, scale: 0.9, transition: leave },
            transition: { layout: spring },
          }
        : {})}
      aria-hidden={present ? undefined : true}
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
    </Root>
  );
}));

/** Keeps the strip scrollable and tells CSS where tabs are hidden so the edges can fade. */
function useStrip(listRef: React.RefObject<HTMLDivElement | null>, count: number) {
  useEffect(() => {
    const list = listRef.current;
    if (!list) return;
    let max = 0; // scrollable distance, measured when the size changes, not on every scroll event
    let raf = 0;
    const fade = () => {
      raf = 0;
      list.toggleAttribute("data-more-l", list.scrollLeft > 2);
      list.toggleAttribute("data-more-r", list.scrollLeft < max - 2);
    };
    const queue = () => void (raf ||= requestAnimationFrame(fade));
    const measure = () => {
      max = list.scrollWidth - list.clientWidth;
      queue();
    };
    measure();
    list.addEventListener("scroll", queue, { passive: true });
    const ro = new ResizeObserver(measure);
    ro.observe(list);
    // a vertical mouse wheel over the strip scrolls it sideways
    const wheel = (e: WheelEvent) => {
      if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) list.scrollBy({ left: e.deltaY });
    };
    list.addEventListener("wheel", wheel, { passive: true });
    return () => {
      cancelAnimationFrame(raf);
      list.removeEventListener("scroll", queue);
      list.removeEventListener("wheel", wheel);
      ro.disconnect();
    };
  }, [listRef, count]);
}

/**
 * The sliding background of the active tab, and keeping the active tab in view. It is the only part of the strip that
 * follows which tab is active, so switching tabs re-renders this and two tabs, never all of them.
 */
function ActiveTabPill({ listRef, order }: { listRef: React.RefObject<HTMLDivElement | null>; order: string }) {
  const activeId = useApp((s) => (inSessions(s) ? null : s.activeId));
  const pillRef = useRef<HTMLElement>(null);

  useEffect(() => {
    const list = listRef.current, pill = pillRef.current;
    if (!list || !pill) return;
    // ONE measurement per change, taken in the next frame (when the browser lays out anyway, so it forces nothing extra);
    // the move itself is a CSS transition, so a switch costs nothing per tab
    let raf = 0;
    const place = () => {
      raf = 0;
      const el = list.querySelector<HTMLElement>(".tab.on");
      pill.style.opacity = el ? "1" : "0";
      if (!el) return;
      pill.style.width = `${el.offsetWidth}px`;
      pill.style.transform = `translate(${el.offsetLeft}px, ${el.offsetTop}px)`;
    };
    const queue = () => void (raf ||= requestAnimationFrame(place));
    queue();
    const ro = new ResizeObserver(queue);
    ro.observe(list);
    // no slide from nowhere on the first placement
    const ready = requestAnimationFrame(() => requestAnimationFrame(() => (pill.dataset.ready = "1")));
    return () => {
      cancelAnimationFrame(raf);
      cancelAnimationFrame(ready);
      ro.disconnect();
    };
  }, [listRef, activeId, order]);

  useEffect(() => {
    const list = listRef.current;
    const el = list?.querySelector<HTMLElement>(".tab.on");
    if (!list || !el) return;
    const margin = 28;
    const l = el.offsetLeft, r = l + el.offsetWidth;
    const target = l < list.scrollLeft + margin ? Math.max(0, l - margin) : r > list.scrollLeft + list.clientWidth - margin ? r - list.clientWidth + margin : null;
    // a short hop glides; a long jump (a new tab at the far end) is immediate, a long glide would feel slow
    if (target !== null) list.scrollTo({ left: target, behavior: Math.abs(target - list.scrollLeft) > list.clientWidth * 1.5 ? "auto" : "smooth" });
  }, [listRef, activeId, order]);

  return <i ref={pillRef} className="tab-pill" aria-hidden />;
}

export function TitleBar() {
  const tabs = useApp((s) => s.tabs);
  const newTab = useApp((s) => s.newTab);
  const listRef = useRef<HTMLDivElement>(null);
  const [maximized, setMaximized] = useState(false);
  useStrip(listRef, tabs.length);

  // layout animation is on for the render where the set or order of tabs changes, and for a moment after so it can finish
  const order = tabs.map((t) => t.id).join("|");
  const seen = useRef(order);
  const [settling, setSettling] = useState(false);
  const animateLayout = seen.current !== order || settling;
  const rich = tabs.length <= RICH_TABS;
  const items = tabs.map((t, i) => <TabItem key={t.id} tab={t} index={i} listRef={listRef} animateLayout={animateLayout} rich={rich} />);


  useLayoutEffect(() => {
    if (seen.current === order) return;
    seen.current = order;
    setSettling(true);
    const t = setTimeout(() => setSettling(false), 380);
    return () => clearTimeout(t);
  }, [order]);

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
          <ActiveTabPill listRef={listRef} order={order} />
          {rich ? (
            <AnimatePresence initial={false} mode="popLayout" presenceAffectsLayout={false}>
              {items}
            </AnimatePresence>
          ) : (
            items
          )}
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
