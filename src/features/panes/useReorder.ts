import { useRef, useState } from "react";

/**
 * Drag an item sideways to reorder it in a row (tabs, chips). While dragging, `onMove(index)` re-orders the
 * list on screen only; `onEnd(from, moved)` fires once on release so the caller sends ONE command.
 * A click that follows a drag is swallowed through `wasDrag()`.
 */
export function useReorder<E extends HTMLElement>(o: {
  index: number;
  listRef: React.RefObject<HTMLElement | null>;
  selector: string;
  /** pointer-downs inside this selector (a close button) never start a drag */
  ignore?: string;
  onMove(to: number): void;
  onEnd(from: number, moved: boolean): void;
}) {
  const elRef = useRef<E>(null);
  const drag = useRef<{ x0: number; rects: DOMRect[]; from: number; to: number; active: boolean; pid: number } | null>(null);
  const justDragged = useRef(false);
  const [dragging, setDragging] = useState(false);

  const onPointerDown = (e: React.PointerEvent) => {
    if (e.button !== 0 || (o.ignore && (e.target as HTMLElement).closest(o.ignore))) return;
    const list = o.listRef.current;
    if (!list || !elRef.current) return;
    const rects = [...list.querySelectorAll<HTMLElement>(o.selector)].map((n) => n.getBoundingClientRect());
    drag.current = { x0: e.clientX, rects, from: o.index, to: o.index, active: false, pid: e.pointerId };
    elRef.current.setPointerCapture(e.pointerId);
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
    // where is the dragged item's centre relative to the original slots?
    const centre = d.rects[d.from].left + d.rects[d.from].width / 2 + dx;
    let to = d.rects.findIndex((r) => centre < r.left + r.width / 2);
    if (to < 0) to = d.rects.length - 1;
    if (to !== d.to) {
      d.to = to;
      o.onMove(to);
    }
    // keep the item under the pointer even though its DOM slot changed
    const shift = d.rects[d.to].left - d.rects[d.from].left;
    elRef.current.style.transform = `translateX(${dx - shift}px)`;
  };

  const end = () => {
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
      const el = elRef.current;
      if (el) {
        // glide the last few pixels into the slot instead of snapping
        const from = el.style.transform;
        el.style.transform = "";
        if (from && !matchMedia("(prefers-reduced-motion: reduce)").matches && document.documentElement.dataset.motion !== "off") {
          el.animate([{ transform: from }, { transform: "translateX(0)" }], { duration: 180, easing: "cubic-bezier(.16, 1, .3, 1)" });
        }
      }
      setDragging(false);
    }
    o.onEnd(d.from, d.active);
  };

  return { elRef, dragging, wasDrag: () => justDragged.current, bind: { onPointerDown, onPointerMove, onPointerUp: end, onPointerCancel: end } };
}
