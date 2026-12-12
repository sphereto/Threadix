import { Fragment, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { call } from "../../lib/tauri";
import { providerForUrl } from "../../lib/providers";
import { splitUrl } from "../../lib/url";
import { Favicon } from "../../components/Favicon";
import { Icon } from "../../components/Icon";
import { NativeSlot } from "../../components/NativeSlot";
import { paneLabel } from "../../state/native";
import { resetWeights, setWeights, togglePane } from "../../state/sessions";
import { useApp } from "../../state/store";
import { BroadcastBar } from "./BroadcastBar";
import { GUTTER, availableWidth, cellKeys, resizePair, weightsFromWidths, widthsFor } from "./layout";
import { openSessions } from "./model";
import type { Isolated } from "../../lib/ws-types";

const NUDGE = 24;

/**
 * The content area (docs/LAYOUT.md): either the active tab's page, or the open sessions side by side with
 * dividers you drag. Tabs and sessions are never shown together.
 * The interface turns weights into pixel widths (layout.ts) and renders each cell at exactly that width.
 */
export function SplitView({ tabCell }: { tabCell: ReactNode }) {
  const ws = useApp((s) => s.ws);
  const rowRef = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  const [live, setLive] = useState<number[] | null>(null);

  const open = useMemo(() => openSessions(ws), [ws]);
  const keys = useMemo(() => cellKeys(open.map((s) => s.id)), [open]);
  const shown = open.length > 0;

  useLayoutEffect(() => {
    const el = rowRef.current;
    if (!el) return;
    const measure = () => setWidth(el.getBoundingClientRect().width);
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, [shown]);

  const widths = live ?? widthsFor(availableWidth(width, keys.length), keys, ws.weights);
  const commit = (next: number[]) => setWeights({ ...ws.weights, ...weightsFromWidths(keys, next) });

  const startDrag = (e: React.PointerEvent, i: number) => {
    e.preventDefault();
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const x0 = e.clientX;
    const base = widths.slice();
    let last = base;
    setLive(base);
    const move = (ev: PointerEvent) => {
      last = resizePair(base, i, ev.clientX - x0);
      setLive(last);
    };
    const up = () => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", up);
      el.removeEventListener("lostpointercapture", up);
      commit(last);
      setLive(null);
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
    el.addEventListener("lostpointercapture", up);
  };

  const onKey = (e: React.KeyboardEvent, i: number) => {
    if (e.key === "ArrowLeft") (e.preventDefault(), commit(resizePair(widths, i, -NUDGE)));
    else if (e.key === "ArrowRight") (e.preventDefault(), commit(resizePair(widths, i, NUDGE)));
    else if (e.key === "Home" || e.key === "Enter") (e.preventDefault(), resetWeights());
  };

  return (
    <div className={`split-wrap${shown ? " multi" : ""}`}>
      <div className="split" ref={rowRef} data-cells={keys.length}>
        {!shown && (
          <section className="cell tabcell" aria-label="Page">
            {tabCell}
          </section>
        )}
        {open.map((s, i) => (
          <Fragment key={s.id}>
            {i > 0 && (
              <div
                className={`dv${live ? " drag" : ""}`}
                style={{ width: GUTTER }}
                role="separator"
                aria-orientation="vertical"
                aria-label="Resize panes (arrow keys, Enter to reset)"
                aria-valuenow={Math.round((widths[i - 1] / (widths.reduce((a, b) => a + b, 0) || 1)) * 100)}
                aria-valuemin={0}
                aria-valuemax={100}
                tabIndex={0}
                onPointerDown={(e) => startDrag(e, i - 1)}
                onDoubleClick={() => resetWeights()}
                onKeyDown={(e) => onKey(e, i - 1)}
              >
                <i />
              </div>
            )}
            <PaneCard session={s} style={{ width: widths[i], flex: "none" }} />
          </Fragment>
        ))}
      </div>
      {shown && <BroadcastBar />}
    </div>
  );
}

function PaneCard({ session, style }: { session: Isolated; style: React.CSSProperties }) {
  const live = useApp((s) => s.paneLive[session.id]);
  const prov = providerForUrl(session.url);
  const { host, rest } = splitUrl(live?.url || session.url);
  const label = paneLabel(session.id);
  return (
    <section className="cell pn" style={style} aria-label={session.name} data-session={session.id}>
      <header className="ph">
        <Favicon color={session.color ?? prov?.color} />
        <div className="pt">
          <b>{session.name}</b>
          <span className="mono">{host + rest}</span>
        </div>
        <button className="ib" title="Reload" aria-label={`Reload ${session.name}`} onClick={() => call("view_reload", { label })}>
          <Icon name="reload" />
        </button>
        <button className="ib" title="Close pane" aria-label={`Close ${session.name} pane`} onClick={() => void togglePane(session.id)}>
          <Icon name="close" />
        </button>
      </header>
      <div className="pb">
        <NativeSlot label={label} note={`${session.name} · native web view`} />
      </div>
    </section>
  );
}
