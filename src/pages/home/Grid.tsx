import { useLayoutEffect, useRef } from "react";
import { moveTo, sized, type Widget } from "../../lib/home";
import { inert } from "../../lib/inert";
import { editHome, useHome } from "../../state/home";
import { Icon } from "../../components/Icon";
import { WidgetView } from "./Widgets";

const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches || document.documentElement.dataset.motion === "off";
const setWidget = (id: string, change: (w: Widget) => Widget, tag: string) => editHome((h) => ({ ...h, widgets: h.widgets.map((x) => (x.id === id ? change(x) : x)) }), tag);
let gesture = 0;

/** The widgets, on 12 columns. While editing they can be dragged, sized by the corner, and removed. */
export function Grid({ now, selected, onSelect }: { now: Date; selected: string | null; onSelect(id: string | null): void }) {
  const widgets = useHome((s) => s.home.widgets);
  const editing = useHome((s) => s.editing);
  const grid = useRef<HTMLDivElement>(null);
  const places = useRef(new Map<string, DOMRect>());
  const drag = useRef<{ id: string; place(): void } | null>(null);
  const cells = () => [...(grid.current?.querySelectorAll<HTMLElement>(".wg") ?? [])];

  // widgets that make room glide to their new place
  useLayoutEffect(() => {
    if (!editing) return places.current.clear();
    const next = new Map<string, DOMRect>();
    for (const el of cells()) {
      const id = el.dataset.id!;
      if (id === drag.current?.id) {
        drag.current.place();
        continue;
      }
      const at = new DOMRect(el.offsetLeft, el.offsetTop, el.offsetWidth, el.offsetHeight);
      const was = places.current.get(id);
      if (was && !still() && (was.x !== at.x || was.y !== at.y)) {
        el.animate([{ translate: `${was.x - at.x}px ${was.y - at.y}px` }, { translate: "0 0" }], { duration: 220, easing: "cubic-bezier(.16, 1, .3, 1)" });
      }
      next.set(id, at);
    }
    places.current = next;
  }, [widgets, editing]);

  const track = (e: React.PointerEvent, onMove: (dx: number, dy: number, ev: PointerEvent) => void, onEnd: () => void) => {
    const { clientX: x0, clientY: y0, pointerId } = e;
    const move = (ev: PointerEvent) => ev.pointerId === pointerId && onMove(ev.clientX - x0, ev.clientY - y0, ev);
    const end = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
      window.removeEventListener("blur", end);
      onEnd();
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
    window.addEventListener("blur", end);
  };

  const startDrag = (x: Widget) => (e: React.PointerEvent<HTMLElement>) => {
    if (!editing || e.button !== 0 || (e.target as HTMLElement).closest(".wg-x, .wg-size")) return;
    const el = e.currentTarget;
    const r = el.getBoundingClientRect();
    const grab = { x: e.clientX - r.left, y: e.clientY - r.top };
    const at = { x: e.clientX, y: e.clientY };
    const tag = `drag-${++gesture}`;
    let over: string | null = null;
    onSelect(x.id);
    const place = () => {
      el.style.translate = "";
      const home = el.getBoundingClientRect();
      el.style.translate = `${at.x - grab.x - home.left}px ${at.y - grab.y - home.top}px`;
    };
    track(
      e,
      (dx, dy, ev) => {
        if (!drag.current) {
          if (Math.hypot(dx, dy) < 5) return;
          drag.current = { id: x.id, place };
          el.classList.add("dragging");
        }
        at.x = ev.clientX;
        at.y = ev.clientY;
        place();
        const hit = cells().find((c) => {
          if (c === el) return false;
          const b = c.getBoundingClientRect();
          return at.x > b.left && at.x < b.right && at.y > b.top && at.y < b.bottom;
        })?.dataset.id ?? null;
        // once per widget entered: two of different sizes would otherwise trade places for ever
        if (hit === over) return;
        over = hit;
        if (hit) editHome((h) => ({ ...h, widgets: moveTo(h.widgets, h.widgets.findIndex((w) => w.id === x.id), h.widgets.findIndex((w) => w.id === hit)) }), tag);
      },
      () => {
        drag.current = null;
        const from = el.style.translate;
        el.style.translate = "";
        el.classList.remove("dragging");
        if (from && !still()) el.animate([{ translate: from }, { translate: "0 0" }], { duration: 180, easing: "cubic-bezier(.16, 1, .3, 1)" });
      },
    );
  };

  const startSize = (x: Widget) => (e: React.PointerEvent<HTMLElement>) => {
    e.preventDefault();
    const g = grid.current!;
    const cell = e.currentTarget.closest<HTMLElement>(".wg")!;
    const gap = parseFloat(getComputedStyle(g).columnGap) || 0;
    const col = (g.clientWidth + gap) / 12;
    const row = (cell.offsetHeight + gap) / x.h;
    const tag = `size-${++gesture}`;
    onSelect(x.id);
    track(e, (dx, dy) => {
      const now = useHome.getState().home.widgets.find((w) => w.id === x.id);
      const next = sized(x, x.w + dx / col, x.h + dy / row);
      if (now && (now.w !== next.w || now.h !== next.h)) setWidget(x.id, (w) => ({ ...w, w: next.w, h: next.h }), tag);
    }, () => {});
  };

  const remove = (id: string) => {
    editHome((h) => ({ ...h, widgets: h.widgets.filter((w) => w.id !== id) }));
    onSelect(null);
  };

  const keys = (x: Widget, i: number) => (e: React.KeyboardEvent) => {
    if (!editing || e.target !== e.currentTarget) return;
    const step = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (step) {
      e.preventDefault();
      if (e.shiftKey) setWidget(x.id, (w) => sized(w, w.w + step[0], w.h + step[1]), `keys-${x.id}`);
      else editHome((h) => ({ ...h, widgets: moveTo(h.widgets, i, Math.max(0, i + (step[0] || step[1]))) }), `keys-${x.id}`);
    } else if (e.key === "Delete") {
      e.preventDefault();
      remove(x.id);
    } else if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      onSelect(x.id);
    }
  };

  return (
    <div className="g" ref={grid}>
      {widgets.map((x, i) => (
        <div
          key={x.id}
          data-id={x.id}
          className={`wg${editing && selected === x.id ? " sel" : ""}${x.tint ? " tinted" : ""}`}
          style={{ "--w": x.w, "--h": x.h, "--tint": x.tint } as React.CSSProperties}
          tabIndex={editing ? 0 : undefined}
          role={editing ? "group" : undefined}
          aria-label={editing ? `${x.label || x.type} widget. Arrows move it, Shift and arrows size it, Delete removes it.` : undefined}
          onPointerDown={startDrag(x)}
          onKeyDown={keys(x, i)}
        >
          <div className="wg-in" {...inert(editing)}>
            <WidgetView x={x} now={now} editing={editing} />
          </div>
          {editing && (
            <>
              <button className="wg-x" tabIndex={-1} aria-label={`Remove ${x.label || x.type}`} onClick={() => remove(x.id)}><Icon name="close" /></button>
              <i className="wg-size" title="Drag to size" onPointerDown={startSize(x)} />
            </>
          )}
        </div>
      ))}
      {!widgets.length && <div className="empty-c wg-none">{editing ? "Add a widget below." : "No widgets. Use the pencil to add some."}</div>}
    </div>
  );
}
