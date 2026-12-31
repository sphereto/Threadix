import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { hasView, paneLabel, tabLabel } from "../../state/native";
import { usePageShot } from "../../state/pageshot";
import { inSessions, useApp } from "../../state/store";

/**
 * A small panel under an anchor element. Native page views paint above DOM, so while it is open the view manager
 * hides them (the same "blockers" the address bar suggestions use). Clicking outside or pressing Escape closes it.
 */
export function Popover({ anchor, label, width = 300, role = "dialog", onClose, children }: {
  anchor: HTMLElement;
  label: string;
  width?: number;
  role?: "dialog" | "menu";
  onClose(): void;
  children: ReactNode;
}) {
  const setBlocker = useApp((s) => s.setBlocker);
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState({ left: 8, top: 0 });

  useLayoutEffect(() => {
    const r = anchor.getBoundingClientRect();
    setPos({ left: Math.max(8, Math.min(Math.round(r.left), window.innerWidth - width - 8)), top: Math.round(r.bottom + 6) });
  }, [anchor, width]);

  useEffect(() => {
    // a still picture takes the page's place first, so it does not blank behind the panel
    let live = true;
    const s = useApp.getState();
    const labels = (inSessions(s) ? s.ws.panes.map(paneLabel) : [tabLabel(s.activeId)]).filter(hasView);
    const shots = s.blockers.includes("chips") ? Promise.resolve() : usePageShot.getState().take(...labels);
    const late = new Promise((r) => setTimeout(r, 400)); // a stuck page gives no picture
    void Promise.race([shots, late]).then(() => live && setBlocker("chips", true));
    return () => {
      live = false;
      setBlocker("chips", false);
    };
  }, [setBlocker]);

  useEffect(() => {
    const first = ref.current?.querySelector<HTMLElement>("input, button, [tabindex='0']");
    first?.focus();
  }, []);

  return (
    <>
      <div className="pop-back" onPointerDown={onClose} />
      <div
        ref={ref}
        className="pop"
        role={role}
        aria-label={label}
        style={{ left: pos.left, top: pos.top, width }}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.stopPropagation();
            onClose();
          }
        }}
      >
        {children}
      </div>
    </>
  );
}
