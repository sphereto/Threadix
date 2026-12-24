import { useRef, useState } from "react";
import { flushSync } from "react-dom";

/**
 * Drag an item sideways to reorder it in a row (tabs, chips), as Chrome does. Nothing moves in the
 * page until the drop: the dragged item follows the pointer and its neighbours slide out of the way
 * with transforms. (Moving the element mid-drag makes the browser lose hold of the pointer.) On
 * release `onMove(to)` re-orders the list once and `onEnd(from, moved)` sends it. Escape cancels.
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
  const justDragged = useRef(false);
  const [dragging, setDragging] = useState(false);
  // the listeners outlive renders: they must call the newest callbacks
  const latest = useRef(o);
  latest.current = o;

  const onPointerDown = (e: React.PointerEvent) => {
    if (e.button !== 0 || (o.ignore && (e.target as HTMLElement).closest(o.ignore))) return;
    const x0 = e.clientX;
    const pid = e.pointerId;
    let drag: { items: HTMLElement[]; rects: DOMRect[]; from: number; to: number; dx: number } | null = null;

    const start = () => {
      const list = latest.current.listRef.current;
      const el = elRef.current;
      if (!list || !el) return null;
      const items = [...list.querySelectorAll<HTMLElement>(latest.current.selector)];
      const from = items.indexOf(el);
      if (from < 0) return null;
      // measured now, not at the press: pressing may select the item and change widths
      const rects = items.map((n) => n.getBoundingClientRect());
      for (const n of items) if (n !== el) n.style.transition = "transform .16s cubic-bezier(.16, 1, .3, 1)";
      setDragging(true);
      return { items, rects, from, to: from, dx: 0 };
    };

    const move = (ev: PointerEvent) => {
      if (ev.pointerId !== pid) return;
      if (!drag) {
        if (Math.abs(ev.clientX - x0) < 5) return;
        drag = start();
        if (!drag) return;
      }
      const { items, rects, from } = drag;
      const own = rects[from];
      // never past the first or the last place
      drag.dx = Math.min(rects[rects.length - 1].right - own.right, Math.max(rects[0].left - own.left, ev.clientX - x0));
      // a neighbour gives way once the dragged edge passes its middle
      let to = from;
      rects.forEach((r, i) => {
        const middle = r.left + r.width / 2;
        if (i > from && own.right + drag!.dx > middle) to = Math.max(to, i);
        if (i < from && own.left + drag!.dx < middle) to = Math.min(to, i);
      });
      drag.to = to;
      const gap = rects.length > 1 ? rects[1].left - rects[0].right : 0;
      const step = own.width + gap;
      items.forEach((n, i) => {
        const shift = i === from ? drag!.dx : i > from && i <= to ? -step : i < from && i >= to ? step : 0;
        n.style.transform = shift ? `translateX(${shift}px)` : "";
      });
    };

    const finish = (drop: boolean) => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", cancel);
      window.removeEventListener("keydown", key, true);
      window.removeEventListener("blur", cancel);
      const d = drag;
      drag = null;
      if (!d) return latest.current.onEnd(latest.current.index, false);
      justDragged.current = true;
      setTimeout(() => (justDragged.current = false), 0);
      const to = drop ? d.to : d.from;
      const { rects, from } = d;
      // where the dragged item's new place is, measured from its old one
      const landed = to > from ? rects[to].right - rects[from].right : rects[to].left - rects[from].left;
      for (const n of d.items) {
        n.style.transition = "";
        n.style.transform = "";
      }
      flushSync(() => {
        if (to !== from) latest.current.onMove(to);
        setDragging(false);
      });
      // glide the last few pixels into the slot instead of snapping
      const off = d.dx - landed;
      if (off && !matchMedia("(prefers-reduced-motion: reduce)").matches && document.documentElement.dataset.motion !== "off") {
        elRef.current?.animate([{ transform: `translateX(${off}px)` }, { transform: "translateX(0)" }], { duration: 140, easing: "cubic-bezier(.16, 1, .3, 1)" });
      }
      latest.current.onEnd(from, true);
    };
    const up = (ev: PointerEvent) => ev.pointerId === pid && finish(true);
    const cancel = () => finish(false);
    const key = (ev: KeyboardEvent) => {
      if (ev.key !== "Escape" || !drag) return;
      ev.preventDefault();
      ev.stopPropagation();
      finish(false);
    };

    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", cancel);
    window.addEventListener("keydown", key, true);
    window.addEventListener("blur", cancel);
  };

  return { elRef, dragging, wasDrag: () => justDragged.current, bind: { onPointerDown } };
}
