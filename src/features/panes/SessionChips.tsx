import { memo, useRef, useState } from "react";
import { providerForUrl } from "../../lib/providers";
import { hostColor, hostOf } from "../../lib/url";
import { Favicon } from "../../components/Favicon";
import { Icon } from "../../components/Icon";
import { commitSessionMove, previewSessionMove, removeSession, togglePane } from "../../state/sessions";
import { useApp } from "../../state/store";
import { tryWs } from "../../state/wsrun";
import { Popover } from "./Popover";
import { SessionEditor } from "./SessionEditor";
import { useReorder } from "./useReorder";
import type { Isolated } from "../../lib/ws-types";

type Panel = { kind: "add" } | { kind: "menu" | "edit" | "remove"; id: string };

export const chipColor = (s: Isolated): string => s.color ?? providerForUrl(s.url)?.color ?? hostColor(hostOf(s.url) || s.name);

const Chip = memo(function Chip({ s, index, open, listRef, onPanel }: {
  s: Isolated;
  index: number;
  open: boolean;
  listRef: React.RefObject<HTMLDivElement | null>;
  onPanel(p: Panel, anchor: HTMLElement): void;
}) {
  const { elRef, dragging, wasDrag, bind } = useReorder<HTMLButtonElement>({
    index,
    listRef,
    selector: ".chip",
    onMove: (to) => previewSessionMove(s.id, to),
    onEnd: (from, moved) => moved && void commitSessionMove(s.id, from),
  });
  return (
    <button
      ref={elRef}
      className={`chip${open ? " on" : ""}${dragging ? " dragging" : ""}`}
      aria-pressed={open}
      title={`${s.name}: click to ${open ? "close" : "open"} the pane, right-click for options`}
      data-session={s.id}
      {...bind}
      onClick={() => !wasDrag() && void togglePane(s.id)}
      onContextMenu={(e) => {
        e.preventDefault();
        onPanel({ kind: "menu", id: s.id }, e.currentTarget);
      }}
      onAuxClick={(e) => e.button === 1 && e.preventDefault()}
      onKeyDown={(e) => {
        if (e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
          e.preventDefault();
          const to = index + (e.key === "ArrowRight" ? 1 : -1);
          void tryWs("isolated_move", { id: s.id, to }).then(() => requestAnimationFrame(() => listRef.current?.querySelector<HTMLElement>(`[data-session="${s.id}"]`)?.focus()));
        }
      }}
    >
      <Favicon color={chipColor(s)} />
      <span>{s.name}</span>
    </button>
  );
});

/** The toolbar's isolated sessions: a chip toggles its pane, right-click edits or removes, drag reorders. */
export function SessionChips() {
  const isolated = useApp((s) => s.ws.isolated);
  const panes = useApp((s) => s.ws.panes);
  const listRef = useRef<HTMLDivElement>(null);
  const addRef = useRef<HTMLButtonElement>(null);
  const [panel, setPanel] = useState<{ p: Panel; anchor: HTMLElement } | null>(null);

  const close = () => {
    const a = panel?.anchor;
    setPanel(null);
    requestAnimationFrame(() => a?.isConnected && a.focus());
  };
  const show = (p: Panel, anchor: HTMLElement) => setPanel({ p, anchor });
  const current = panel && panel.p.kind !== "add" ? isolated.find((s) => s.id === (panel.p as { id: string }).id) : undefined;

  return (
    <div className="chips" role="group" aria-label="Sessions">
      <div className="chip-list" ref={listRef}>
        {isolated.map((s, i) => (
          <Chip key={s.id} s={s} index={i} open={panes.includes(s.id)} listRef={listRef} onPanel={show} />
        ))}
      </div>
      <button
        ref={addRef}
        className={isolated.length === 0 ? "chip chip-add-wide" : "ib chip-add"}
        title="Add a session"
        aria-label="Add a session"
        aria-expanded={panel?.p.kind === "add"}
        onClick={() => show({ kind: "add" }, addRef.current!)}
      >
        <Icon name="plus" />
        {isolated.length === 0 && <span>Add session</span>}
      </button>

      {panel?.p.kind === "add" && (
        <Popover anchor={panel.anchor} label="Add a session" width={320} onClose={close}>
          <SessionEditor onDone={close} />
        </Popover>
      )}
      {panel && current && panel.p.kind === "edit" && (
        <Popover anchor={panel.anchor} label={`Edit ${current.name}`} width={320} onClose={close}>
          <SessionEditor session={current} onDone={close} />
        </Popover>
      )}
      {panel && current && panel.p.kind === "menu" && (
        <Popover anchor={panel.anchor} label={`${current.name} options`} width={224} role="menu" onClose={close}>
          <div className="mn">
            <button className="mi" role="menuitem" onClick={() => (close(), void togglePane(current.id))}>
              <Icon name="split" /> <span>{panes.includes(current.id) ? "Close pane" : "Open pane"}</span>
            </button>
            <button className="mi" role="menuitem" onClick={() => setPanel({ p: { kind: "edit", id: current.id }, anchor: panel.anchor })}>
              <Icon name="gear" /> <span>Edit…</span>
            </button>
            <button className="mi" role="menuitem" onClick={() => setPanel({ p: { kind: "remove", id: current.id }, anchor: panel.anchor })}>
              <Icon name="trash" /> <span>Remove…</span>
            </button>
          </div>
        </Popover>
      )}
      {panel && current && panel.p.kind === "remove" && (
        <Popover anchor={panel.anchor} label={`Remove ${current.name}`} width={288} onClose={close}>
          <div className="ed">
            <div className="ed-h">Remove {current.name}?</div>
            <p className="ed-note">Its chip and pane go away. Your tabs are not affected.</p>
            <div className="ed-f">
              <button className="lk" onClick={close}>
                Cancel
              </button>
              <button className="lk danger" onClick={() => (close(), void removeSession(current.id))}>
                Remove
              </button>
            </div>
          </div>
        </Popover>
      )}
    </div>
  );
}
