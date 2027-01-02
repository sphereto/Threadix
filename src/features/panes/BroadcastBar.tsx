import { useLayoutEffect, useMemo, useRef } from "react";
import { IS_MAC, call } from "../../lib/tauri";
import { buildSendScript, promptHost, providerForUrl } from "../../lib/providers";
import { Icon } from "../../components/Icon";
import { evalInView, paneLabel } from "../../state/native";
import { useApp } from "../../state/store";
import { broadcastTargets, openSessions } from "./model";
import { toast } from "./toast";

/** One prompt, sent to every open pane that is switched on. The tab page is never a target. */
export function BroadcastBar() {
  const ws = useApp((s) => s.ws);
  const live = useApp((s) => s.paneLive);
  const { draft, off } = useApp((s) => s.broadcast);
  const nonce = useApp((s) => s.promptNonce);
  const setDraft = useApp((s) => s.setDraft);
  const toggle = useApp((s) => s.toggleBroadcastTarget);
  const taRef = useRef<HTMLTextAreaElement>(null);

  const open = useMemo(() => openSessions(ws), [ws]);
  const targets = broadcastTargets(open.map((s) => s.id), off);
  const canSend = draft.trim().length > 0 && targets.length > 0;
  const mod = IS_MAC ? "⌘" : "Ctrl";

  // grow the prompt box with its content (up to ~5 lines)
  useLayoutEffect(() => {
    const el = taRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = Math.min(el.scrollHeight, 120) + "px";
  }, [draft]);

  // focus requests (a pane opened, Ctrl+Shift+A): pull keyboard focus back from a native page first
  useLayoutEffect(() => {
    if (nonce === 0) return;
    let cancelled = false;
    void call("ui_focus").then(() => !cancelled && taRef.current?.focus());
    return () => {
      cancelled = true;
    };
  }, [nonce]);

  const send = () => {
    const text = draft.trim();
    if (!text || targets.length === 0) return;
    const away: string[] = [];
    for (const s of open) {
      if (!targets.includes(s.id)) continue;
      const host = promptHost(s.url, live[s.id]?.url);
      if (host) void evalInView(paneLabel(s.id), buildSendScript(providerForUrl(`https://${host}`), text, host));
      else away.push(s.name);
    }
    if (away.length) toast(`Not sent to ${away.join(", ")}: another site is open there`);
    if (away.length < targets.length) setDraft("");
  };

  const n = targets.length;
  return (
    <div className="bc-wrap">
      <div className="bc">
        <Icon name="forward" />
        <textarea
          ref={taRef}
          rows={1}
          value={draft}
          placeholder={`Send one prompt to ${n} pane${n === 1 ? "" : "s"}`}
          aria-label="Prompt for all panes"
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
              e.preventDefault();
              send();
            }
          }}
        />
        <div className="tools">
          {open.length > 1 &&
            open.map((s) => {
              const isOff = off.includes(s.id);
              return (
                <button
                  key={s.id}
                  className={`tog${isOff ? " off" : ""}`}
                  aria-pressed={!isOff}
                  title={`${isOff ? "Include" : "Exclude"} ${s.name}`}
                  aria-label={`${isOff ? "Include" : "Exclude"} ${s.name} in the prompt`}
                  onClick={() => toggle(s.id)}
                >
                  <i style={{ background: s.color ?? providerForUrl(s.url)?.color ?? "var(--tx3)" }} />
                </button>
              );
            })}
          <kbd>{mod} ↵</kbd>
          <button className="ib send" title={`Send to ${n} pane${n === 1 ? "" : "s"}`} aria-label="Send prompt" disabled={!canSend} onClick={send}>
            <Icon name="arrowUp" />
          </button>
        </div>
      </div>
    </div>
  );
}
