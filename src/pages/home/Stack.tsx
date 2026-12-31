import { useEffect, useRef } from "react";
import { Icon } from "../../components/Icon";

export interface StackItem {
  id: string;
  title: string;
  when: string;
  icon: React.ReactNode;
  open(): void;
}

/** A pile of cards, as on a phone's lock screen: the newest in front, the rest behind it. */
export function Pile({ items, empty, onExpand }: { items: StackItem[]; empty: string; onExpand(): void }) {
  if (!items.length) return <div className="empty-c">{empty}</div>;
  const [first] = items;
  const more = items.length - 1;
  return (
    <div className={`stk${more ? "" : " one"}`}>
      {more > 1 && <div className="c b2" />}
      {more > 0 && <div className="c b1" />}
      <button className="c f row" aria-expanded={more ? false : undefined} onClick={more ? onExpand : first.open}>
        {first.icon}
        <span>{first.title}</span>
        <small>{more ? `${more} more` : first.when}</small>
      </button>
    </div>
  );
}

const SWIPE = 90;

/** The pile opened up. It takes the place of what was there and scrolls inside it, so the page never grows. */
export function Opened({ title, items, onClose, onClear, onDismiss }: { title: string; items: StackItem[]; onClose(): void; onClear?(): void; onDismiss?(id: string): void }) {
  const list = useRef<HTMLUListElement>(null);
  useEffect(() => list.current?.querySelector("button")?.focus({ preventScroll: true }), []);
  // the last one was dismissed
  useEffect(() => {
    if (!items.length) onClose();
  }, [items.length, onClose]);

  const swipe = (id: string) => (e: React.PointerEvent<HTMLLIElement>) => {
    if (!onDismiss || e.button !== 0 || (e.target as HTMLElement).closest(".x")) return;
    const el = e.currentTarget;
    const x0 = e.clientX;
    let dx = 0;
    const move = (ev: PointerEvent) => {
      const raw = ev.clientX - x0;
      if (!dx && Math.abs(raw) < 6) return;
      dx = Math.min(0, raw) || -0.01;
      el.style.translate = `${dx}px 0`;
      el.style.opacity = String(Math.max(0.2, 1 + dx / 260));
    };
    const end = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
      if (dx) {
        // letting go must not count as a click on the card
        const swallow = (c: Event) => (c.stopPropagation(), c.preventDefault());
        el.addEventListener("click", swallow, { capture: true });
        setTimeout(() => el.removeEventListener("click", swallow, { capture: true }), 0);
      }
      if (dx <= -SWIPE) return onDismiss(id);
      el.style.translate = "";
      el.style.opacity = "";
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
  };

  return (
    <div
      className="act-open"
      role="group"
      aria-label={title}
      onKeyDown={(e) => {
        if (e.key !== "Escape") return;
        e.stopPropagation();
        onClose();
      }}
    >
      <div className="k sec act-h">
        <span>{title} · {items.length}</span>
        <span>
          {onClear && <button className="lk" onClick={onClear}>Clear all</button>}
          <button className="lk" onClick={onClose}>Show less</button>
        </span>
      </div>
      <ul ref={list} className="act-list">
        {items.map((x) => (
          <li key={x.id} onPointerDown={swipe(x.id)}>
            <button className="row" onClick={x.open}>
              {x.icon}
              <span>{x.title}</span>
              <small>{x.when}</small>
            </button>
            {onDismiss && <button className="ib x" aria-label={`Dismiss ${x.title}`} onClick={() => onDismiss(x.id)}><Icon name="close" /></button>}
          </li>
        ))}
      </ul>
    </div>
  );
}
