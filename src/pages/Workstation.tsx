import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { IS_MAC, call } from "../lib/tauri";
import { splitUrl } from "../lib/url";
import { PROVIDERS, buildSendScript, providerById, providerForUrl, type Provider } from "../lib/providers";
import { Favicon } from "../components/Favicon";
import { Icon } from "../components/Icon";
import { NativeSlot } from "../components/NativeSlot";
import { evalInView, paneLabel } from "../state/native";
import { useApp } from "../state/store";
import type { Tab, Pane } from "../types";

const MIN_PANE = 260;

function ProviderButton({ p, onClick }: { p: Provider; onClick: () => void }) {
  return (
    <button className="prov" onClick={onClick}>
      <Favicon color={p.color} />
      {p.name}
    </button>
  );
}

export function Workstation({ tab }: { tab: Tab }) {
  const ws = tab.ws!;
  const { panes, draft, off } = ws;
  const addPane = useApp((s) => s.addPane);
  const removePane = useApp((s) => s.removePane);
  const setWeights = useApp((s) => s.setPaneWeights);
  const setDraft = useApp((s) => s.setDraft);
  const toggle = useApp((s) => s.togglePaneInBroadcast);
  const rowRef = useRef<HTMLDivElement>(null);
  const taRef = useRef<HTMLTextAreaElement>(null);
  const [adding, setAdding] = useState(false);
  const [dragging, setDragging] = useState<number | null>(null);

  const targets = useMemo(() => panes.filter((p) => !off.includes(p.id)), [panes, off]);
  const free = PROVIDERS.filter((p) => !panes.some((x) => x.provider === p.id));
  const canSend = draft.trim().length > 0 && targets.length > 0;
  const mod = IS_MAC ? "⌘" : "Ctrl";

  // grow the prompt box with its content (up to ~5 lines)
  useLayoutEffect(() => {
    const el = taRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = Math.min(el.scrollHeight, 120) + "px";
  }, [draft]);

  const send = () => {
    const text = draft.trim();
    if (!text || targets.length === 0) return;
    for (const p of targets) {
      const prov = providerById(p.provider) ?? providerForUrl(p.url);
      void evalInView(paneLabel(tab.id, p.id), buildSendScript(prov, text));
    }
    setDraft(tab.id, "");
  };

  /* ── divider dragging: converts weights ⇄ pixels so panes keep their min width ── */
  const pxWidths = (): number[] => [...(rowRef.current?.querySelectorAll<HTMLElement>(".pn") ?? [])].map((n) => n.getBoundingClientRect().width);
  const applyPx = (px: number[]) => {
    const avg = px.reduce((a, b) => a + b, 0) / px.length || 1;
    setWeights(tab.id, Object.fromEntries(panes.map((p, i) => [p.id, px[i] / avg])));
  };
  const nudge = (i: number, delta: number, base?: number[]) => {
    const px = base ?? pxWidths();
    if (px.length < 2) return;
    const pair = px[i] + px[i + 1];
    const left = Math.max(MIN_PANE, Math.min(pair - MIN_PANE, px[i] + delta));
    const next = [...px];
    next[i] = left;
    next[i + 1] = pair - left;
    applyPx(next);
  };
  const startDrag = (e: React.PointerEvent, i: number) => {
    e.preventDefault();
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const x0 = e.clientX;
    const base = pxWidths();
    setDragging(i);
    const move = (ev: PointerEvent) => nudge(i, ev.clientX - x0, base);
    const up = () => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", up);
      el.removeEventListener("lostpointercapture", up);
      setDragging(null);
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
    el.addEventListener("lostpointercapture", up);
  };
  const resetAll = () => setWeights(tab.id, Object.fromEntries(panes.map((p) => [p.id, 1])));

  useEffect(() => {
    if (panes.length > 0) taRef.current?.focus();
  }, [panes.length]);

  if (panes.length === 0) {
    return (
      <main className="ws">
        <div className="ws-empty">
          <h2>AI workstation</h2>
          <p>Ask several assistants the same question at once. Pick where to start:</p>
          <div className="prov-row">
            {PROVIDERS.map((p) => (
              <ProviderButton key={p.id} p={p} onClick={() => addPane(tab.id, p.id)} />
            ))}
          </div>
        </div>
      </main>
    );
  }

  return (
    <main className="ws">
      <div className="row" ref={rowRef}>
        {panes.map((p, i) => (
          <PaneView
            key={p.id}
            tabId={tab.id}
            pane={p}
            last={i === panes.length - 1}
            dragging={dragging === i}
            onClose={() => removePane(tab.id, p.id)}
            onDragStart={(e) => startDrag(e, i)}
            onKey={(e) => {
              if (e.key === "ArrowLeft") (e.preventDefault(), nudge(i, -24));
              else if (e.key === "ArrowRight") (e.preventDefault(), nudge(i, 24));
              else if (e.key === "Home" || e.key === "Enter") (e.preventDefault(), resetAll());
            }}
            onReset={resetAll}
          />
        ))}
      </div>

      <div className="bc-wrap">
        {adding && free.length > 0 && panes.length < 4 && (
          <div className="add-strip" role="group" aria-label="Add an AI pane">
            {free.map((p) => (
              <ProviderButton key={p.id} p={p} onClick={() => (addPane(tab.id, p.id), setAdding(false))} />
            ))}
          </div>
        )}
        <div className="bc">
          <Icon name="forward" />
          <textarea
            ref={taRef}
            rows={1}
            value={draft}
            placeholder={`Send one prompt to ${targets.length} pane${targets.length === 1 ? "" : "s"}`}
            aria-label="Prompt for all panes"
            onChange={(e) => setDraft(tab.id, e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
                e.preventDefault();
                send();
              }
            }}
          />
          <div className="tools">
            {panes.length > 1 &&
              panes.map((p) => {
                const prov = providerById(p.provider);
                const isOff = off.includes(p.id);
                return (
                  <button key={p.id} className={`tog${isOff ? " off" : ""}`} aria-pressed={!isOff} title={`${isOff ? "Include" : "Exclude"} ${prov?.name ?? "pane"}`} onClick={() => toggle(tab.id, p.id)}>
                    <i style={{ background: prov?.color ?? "var(--tx3)" }} />
                  </button>
                );
              })}
            {panes.length < 4 && free.length > 0 && (
              <button className="ib" style={{ width: 28, height: 28, borderRadius: 14 }} title="Add AI pane" aria-label="Add AI pane" aria-expanded={adding} onClick={() => setAdding((v) => !v)}>
                <Icon name="plus" />
              </button>
            )}
            <kbd>{mod} ↵</kbd>
            <button className="ib send" title={`Send to ${targets.length} pane${targets.length === 1 ? "" : "s"}`} aria-label="Send prompt" disabled={!canSend} onClick={send}>
              <Icon name="arrowUp" />
            </button>
          </div>
        </div>
      </div>
    </main>
  );
}

function PaneView({
  tabId, pane, last, dragging, onClose, onDragStart, onKey, onReset,
}: {
  tabId: string;
  pane: Pane;
  last: boolean;
  dragging: boolean;
  onClose: () => void;
  onDragStart: (e: React.PointerEvent) => void;
  onKey: (e: React.KeyboardEvent) => void;
  onReset: () => void;
}) {
  const prov = providerById(pane.provider);
  const { host, rest } = splitUrl(pane.url);
  const label = paneLabel(tabId, pane.id);
  return (
    <div className="it">
      <section className="pn" style={{ flex: `${pane.w} 1 0px` }} aria-label={prov?.name ?? "AI pane"}>
        <header className="ph">
          <Favicon color={prov?.color} />
          <div className="pt">
            <b>{prov?.name ?? host}</b>
            <span className="mono">{host + rest}</span>
          </div>
          <button className="ib" title="Reload" aria-label="Reload pane" onClick={() => call("view_reload", { label })}>
            <Icon name="reload" />
          </button>
          <button className="ib" title="Close pane" aria-label="Close pane" onClick={onClose}>
            <Icon name="close" />
          </button>
        </header>
        <div className="pb">
          <NativeSlot label={label} note={`${prov?.name ?? "AI"} · native web view`} />
        </div>
      </section>
      {!last && (
        <div
          className={`dv${dragging ? " drag" : ""}`}
          role="separator"
          aria-orientation="vertical"
          aria-label="Resize panes (arrow keys, Enter to reset)"
          tabIndex={0}
          onPointerDown={onDragStart}
          onDoubleClick={onReset}
          onKeyDown={onKey}
        >
          <i />
        </div>
      )}
    </div>
  );
}
