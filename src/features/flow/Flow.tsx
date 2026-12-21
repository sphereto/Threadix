import { useEffect, useId, useRef, useState, type FormEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { WindowBar } from "../lock/WindowBar";
import { useApp } from "../../state/store";
import "./flow.css";

type Props = {
  title: string;
  sub?: ReactNode;
  /** Changes when the step changes, so the new step animates in and takes focus. */
  step?: number;
  action: string;
  ready?: boolean;
  busy?: boolean;
  /** Something was entered, so leaving asks first. */
  dirty?: boolean;
  onNext: () => void;
  /** Present after the first step. */
  onBack?: () => void;
  onClose: () => void;
  leaveLabel?: string;
  children?: ReactNode;
};

/** A full-screen, one-thing-at-a-time flow: centred content, one button, a quiet way back at the bottom. */
export function Flow({ title, sub, step = 0, action, ready = true, busy = false, dirty = false, onNext, onBack, onClose, leaveLabel = "Cancel", children }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const body = useRef<HTMLFormElement>(null);
  const [asking, setAsking] = useState(false);
  const id = useId();

  useEffect(() => {
    const d = ref.current;
    const from = document.activeElement as HTMLElement | null;
    // Native page views paint above the interface, so they are hidden while a flow is open.
    useApp.getState().setBlocker("flow", true);
    d?.showModal();
    return () => {
      useApp.getState().setBlocker("flow", false);
      d?.close();
      from?.focus();
    };
  }, []);

  useEffect(() => {
    const el = body.current?.querySelector<HTMLElement>("input:not([type=file]):not(:disabled), [aria-pressed=true]") ?? body.current?.querySelector<HTMLElement>(".flow-go");
    el?.focus();
  }, [step, asking]);

  const leave = () => (busy ? undefined : dirty ? setAsking(true) : onClose());
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (asking) onClose();
    else if (ready && !busy) onNext();
  };

  return createPortal(
    <dialog
      ref={ref}
      className="flow"
      aria-labelledby={id}
      onCancel={(e) => e.preventDefault()}
      onPointerDown={(e) => e.stopPropagation()}
      onKeyDown={(e) => {
        e.stopPropagation(); // app shortcuts stay off while a flow is open
        if (e.key === "Escape") {
          e.preventDefault();
          if (asking) setAsking(false);
          else leave();
        }
      }}
    >
      <WindowBar />
      <form ref={body} className="flow-body" onSubmit={submit}>
        <div className="flow-col" key={asking ? "ask" : step}>
          <i className="flow-mark" aria-hidden="true" />
          <h1 id={id}>{asking ? "Discard changes?" : title}</h1>
          <p>{asking ? "What you entered won’t be saved." : sub}</p>
          {/* kept mounted while asking, so nothing typed is lost */}
          <div className="flow-fields" hidden={asking}>{children}</div>
          <button className="btn pri flow-go" disabled={!asking && (!ready || busy)}>{asking ? "Discard" : action}</button>
        </div>
      </form>
      <button type="button" className="flow-back" disabled={busy} onClick={() => (asking ? setAsking(false) : onBack ? onBack() : leave())}>
        {asking ? "Keep editing" : onBack ? "Back" : leaveLabel}
      </button>
    </dialog>,
    document.body,
  );
}
