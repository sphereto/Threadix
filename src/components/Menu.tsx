import { useEffect, useRef, type ReactNode } from "react";
import { shortcutText } from "../lib/shortcut-text";
import { Icon, type IconName } from "./Icon";

/** Any menu of ours. Arrow keys, Home and End move; a letter jumps to the next item that starts with it. */
export function Menu({ label, part, onClose, children }: { label: string; /** one section of a larger panel: it opens at the top, not here */ part?: boolean; onClose?(): void; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (part) return;
    ref.current?.focus({ preventScroll: true });
    ref.current?.scrollIntoView({ block: "nearest" }); // one opened at the end of a page
  }, [part]);
  const onKeyDown = (e: React.KeyboardEvent) => {
    if ((e.target as HTMLElement).closest("input") || e.ctrlKey || e.altKey || e.metaKey) return;
    const all = [...ref.current!.querySelectorAll<HTMLElement>(".mi:not(:disabled)")];
    const at = all.indexOf(document.activeElement as HTMLElement);
    let to: HTMLElement | undefined;
    if (e.key === "ArrowDown") to = all[(at + 1) % all.length];
    else if (e.key === "ArrowUp") to = all[(at < 1 ? all.length : at) - 1];
    else if (e.key === "Home") to = all[0];
    else if (e.key === "End") to = all[all.length - 1];
    else if (e.key === "Escape" && onClose) {
      e.stopPropagation();
      return onClose();
    } else if (/^\S$/.test(e.key)) to = [...all.slice(at + 1), ...all.slice(0, at + 1)].find((x) => x.textContent?.trim().toLowerCase().startsWith(e.key.toLowerCase()));
    if (!to) return;
    e.preventDefault();
    to.focus();
  };
  return <div ref={ref} className="mn" role="menu" aria-label={label} tabIndex={-1} onKeyDown={onKeyDown}>{children}</div>;
}

/** `cmd`: the command it runs, to show its keys. `keys`: keys the page itself handles, such as Ctrl+C. */
export function MenuItem({ icon, image, cmd, keys, danger, disabled, checked, onClick, children }: {
  icon?: IconName;
  image?: string | null;
  cmd?: string;
  keys?: string;
  danger?: boolean;
  disabled?: boolean;
  /** given: one of several, of which one is on */
  checked?: boolean;
  onClick(): void;
  children: ReactNode;
}) {
  const hint = keys ?? (cmd ? shortcutText(cmd) : "");
  return (
    <button type="button" className={`mi${danger ? " danger" : ""}`} role={checked === undefined ? "menuitem" : "menuitemradio"} aria-checked={checked} aria-keyshortcuts={hint || undefined} disabled={disabled} onClick={onClick}>
      {image ? <img className="mi-img" src={image} alt="" /> : icon ? <Icon name={icon} /> : <i className="mi-img" />}
      <span>{children}</span>
      {hint && <kbd aria-hidden="true">{hint}</kbd>}
    </button>
  );
}
