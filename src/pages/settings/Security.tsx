import { useState, type FormEvent } from "react";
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

  const configured = !!status?.configured;
  const bad = next ? problem(next) : null;
  const ready = !busy && (!configured || cur !== "") && next !== "" && !bad && next === again;
  const close = () => (setOpen(false), setCur(""), setNext(""), setAgain(""));

  const save = async (e: FormEvent) => {
    e.preventDefault();
    if (!ready) return;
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
    } finally {
      setBusy(false);
    }
  };

  const field = (label: string, value: string, set: (v: string) => void, autoFocus = false) => (
    <input className="field" type="password" autoComplete="off" spellCheck={false} aria-label={label} placeholder={label} value={value} autoFocus={autoFocus} disabled={busy} onChange={(e) => set(e.target.value)} />
  );

  return (
    <>
      <Row title="Lock now" hint="Hides every page and asks for your PIN or passphrase again (Ctrl+Shift+L)">
        <button className="btn" disabled={!configured} onClick={() => void lockNow()}>Lock</button>
      </Row>
      <Row title={configured ? "PIN or passphrase" : "No lock set up"} hint={status?.kind ? `Currently a ${KIND[status.kind].toLowerCase()}. ${RULE_TEXT}` : RULE_TEXT}>
        {!open && <button className="btn" onClick={() => (setOpen(true), setNote(null))}>{configured ? "Change…" : "Set up…"}</button>}
      </Row>
      {open && (
        <div className="rw">
          <form className="lk-set" onSubmit={save} style={{ marginLeft: "auto" }}>
            {configured && field("Current PIN or passphrase", cur, setCur, true)}
            {field("New PIN or passphrase", next, setNext, !configured)}
            {field("New one again", again, setAgain)}
            {bad && <div className="lk-msg err">{bad}</div>}
            {next && !bad && again && next !== again && <div className="lk-msg err">The two don’t match.</div>}
            <div style={{ display: "flex", gap: 8 }}>
              <button type="button" className="btn" onClick={close} disabled={busy}>Cancel</button>
              <button className="btn" disabled={!ready}>{busy ? "Saving…" : "Save"}</button>
            </div>
          </form>
        </div>
      )}
      {note && (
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
