import { useState } from "react";
import { Flow } from "../../features/flow/Flow";
import { Row } from "../../components/Controls";
import { RULE_TEXT, problem } from "../../features/lock/rules";
import { changeSecret, lockNow, setup, useLock } from "../../features/lock/state";
import "../../features/lock/lock.css";

const KIND = { pin: "6-digit PIN", passphrase: "Passphrase" } as const;

/** Settings → Lock: lock now, and change the PIN or passphrase. */
export default function Security() {
  const status = useLock((s) => s.status);
  const [open, setOpen] = useState(false);
  const [cur, setCur] = useState("");
  const [next, setNext] = useState("");
  const [again, setAgain] = useState("");
  const [note, setNote] = useState<{ text: string; kind: "ok" | "err" } | null>(null);
  const [busy, setBusy] = useState(false);
  const [step, setStep] = useState(0);

  const configured = !!status?.configured;
  const bad = next ? problem(next) : null;
  const close = () => (setOpen(false), setCur(""), setNext(""), setAgain(""), setStep(0));

  const save = async () => {
    setBusy(true);
    setNote(null);
    try {
      if (configured) await changeSecret(cur, next);
      else await setup(next);
      close();
      setNote({ text: configured ? "Changed. Use the new one next time you unlock." : "Lock created.", kind: "ok" });
    } catch (err) {
      setNote({ text: err instanceof Error ? err.message : String(err), kind: "err" });
      setCur("");
      setStep(0);
    } finally {
      setBusy(false);
    }
  };

  const field = (label: string, value: string, set: (v: string) => void) => (
    <input className="field" type="password" autoComplete="off" spellCheck={false} aria-label={label} placeholder={label} value={value} disabled={busy} onChange={(e) => set(e.target.value)} />
  );
  const first = configured && step === 0;

  return (
    <>
      <Row title="Lock now" hint="Hides every page and asks for your PIN or passphrase again (Ctrl+Shift+L)">
        <button className="btn" disabled={!configured} onClick={() => void lockNow()}>Lock</button>
      </Row>
      <Row title={configured ? "PIN or passphrase" : "No lock set up"} hint={status?.kind ? `Currently a ${KIND[status.kind].toLowerCase()}. ${RULE_TEXT}` : RULE_TEXT}>
        <button className="btn" onClick={() => (setOpen(true), setNote(null))}>{configured ? "Change…" : "Set up…"}</button>
      </Row>
      {open && (
        <Flow
          title={first ? "Confirm it’s you" : "Choose a new one"}
          sub={first ? "Enter your current PIN or passphrase." : RULE_TEXT}
          step={step}
          action={first ? "Continue" : busy ? "Saving…" : "Save"}
          ready={first ? cur !== "" : next !== "" && !bad && next === again}
          busy={busy}
          dirty={!!(cur || next || again)}
          onNext={() => (first ? (setNote(null), setStep(1)) : void save())}
          onBack={configured && step === 1 ? () => setStep(0) : undefined}
          onClose={close}
        >
          {first ? (
            field("Current PIN or passphrase", cur, setCur)
          ) : (
            <>
              {field("New PIN or passphrase", next, setNext)}
              {field("New one again", again, setAgain)}
            </>
          )}
          {bad && <div className="lk-msg err">{bad}</div>}
          {next && !bad && again && next !== again && <div className="lk-msg err">The two don’t match.</div>}
          {note?.kind === "err" && <div className="lk-msg err" role="alert">{note.text}</div>}
        </Flow>
      )}
      {note && !open && (
        <div className="rw">
          <div className={`lk-set`} style={{ marginLeft: "auto" }}>
            <div className={`lk-msg ${note.kind}`} role="status">{note.text}</div>
          </div>
        </div>
      )}
      <Row title="Saved data" hint="For now the lock keeps people out of the app. The files in your data folder are not encrypted yet; that comes with encrypted storage." />
    </>
  );
}
