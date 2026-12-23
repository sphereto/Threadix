import { useEffect, useState } from "react";
import { Flow } from "../../features/flow/Flow";
import { Row } from "../../components/Controls";
import { RULE_TEXT, problem } from "../../features/lock/rules";
import { changeSecret, lockNow, useLock } from "../../features/lock/state";
import { call } from "../../lib/tauri";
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
  /** The open flow removes the password instead of choosing one. */
  const [removing, setRemoving] = useState(false);
  const [portable, setPortable] = useState(false);
  useEffect(() => void call<{ portable?: boolean }>("app_info").then((i) => setPortable(!!i?.portable)).catch(() => {}), []);

  const guarded = !!status?.protected;
  const bad = next ? problem(next) : null;
  const close = () => (setOpen(false), setCur(""), setNext(""), setAgain(""), setStep(0), setRemoving(false));

  const save = async () => {
    setBusy(true);
    setNote(null);
    try {
      // an empty current one sets the first password, an empty new one removes it
      await changeSecret(guarded ? cur : "", removing ? "" : next);
      close();
      setNote({ text: removing ? "Password removed." : guarded ? "Changed. Use the new one next time you unlock." : "Password set.", kind: "ok" });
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
  const first = guarded && step === 0;

  return (
    <>
      <Row title="Lock now" hint={guarded ? "Hides every page and asks for your PIN or passphrase again (Ctrl+Shift+L)" : "Needs a password"}>
        <button className="btn" disabled={!guarded} onClick={() => void lockNow()}>Lock</button>
      </Row>
      <Row title="Password" hint={guarded && status?.kind ? `On: a ${KIND[status.kind].toLowerCase()}. ${RULE_TEXT}` : "Off. Threadix opens without asking"}>
        <div style={{ display: "flex", gap: 8 }}>
          {guarded && <button className="btn" onClick={() => (setRemoving(true), setOpen(true), setNote(null))}>Turn off…</button>}
          <button className="btn" onClick={() => (setOpen(true), setNote(null))}>{guarded ? "Change…" : "Set up…"}</button>
        </div>
      </Row>
      {portable && !guarded && (
        <div className="rw" role="alert">
          <div className="lk-msg err">This portable copy has no password. Anyone who has the drive can read your history and bookmarks.</div>
        </div>
      )}
      {open && (
        <Flow
          title={removing ? "Turn off the password" : first ? "Confirm it’s you" : "Choose a password"}
          sub={removing ? "Your data will no longer be protected. Enter your current PIN or passphrase." : first ? "Enter your current PIN or passphrase." : RULE_TEXT}
          step={step}
          action={removing ? (busy ? "Saving…" : "Turn off") : first ? "Continue" : busy ? "Saving…" : "Save"}
          ready={first ? cur !== "" : next !== "" && !bad && next === again}
          busy={busy}
          dirty={!!(cur || next || again)}
          onNext={() => (first && !removing ? (setNote(null), setStep(1)) : void save())}
          onBack={guarded && step === 1 ? () => setStep(0) : undefined}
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
      <Row title="Saved data" hint={guarded ? "History, bookmarks, tabs and settings are encrypted with your password. Cookies are protected by your Windows account" : "Not protected while the password is off. Cookies are still protected by your Windows account"} />
    </>
  );
}
