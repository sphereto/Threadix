import { useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import { call } from "../../lib/tauri";
import { Icon } from "../../components/Icon";
import { Segmented } from "../../components/Controls";
import { PIN_LEN, RULE_TEXT, clock, problem, type SecretKind } from "./rules";
import { refresh, setup, unlock, useLock } from "./state";
import "./lock.css";

const msg = (e: unknown) => (e instanceof Error ? e.message : String(e));

function Padlock() {
  return (
    <svg className="lk-glyph" viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="5" y="11" width="14" height="9" rx="2.5" />
      <path d="M8 11V8a4 4 0 0 1 8 0v3" />
    </svg>
  );
}

/** Same window buttons as the title bar, so a locked app can still be minimised or closed. */
function WindowBar() {
  return (
    <div className="bar lk-bar" data-tauri-drag-region>
      <div className="brand" data-tauri-drag-region>
        <i />
        <span>Threadix</span>
      </div>
      <div className="tabs" data-tauri-drag-region />
      <div className="wc">
        <button className="ib" title="Minimize" aria-label="Minimize" onClick={() => call("win_minimize")}>
          <Icon name="min" />
        </button>
        <button className="ib close" title="Close" aria-label="Close window" onClick={() => call("win_close")}>
          <Icon name="close" />
        </button>
      </div>
    </div>
  );
}

/** Seconds left of a lockout, ticking once a second. `0` when a try is allowed. */
function useCountdown(): number {
  const retryAt = useLock((s) => s.retryAt);
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    if (!retryAt) return;
    setNow(Date.now());
    const id = setInterval(() => setNow(Date.now()), 250);
    return () => clearInterval(id);
  }, [retryAt]);
  return retryAt ? Math.max(0, Math.ceil((retryAt - now) / 1000)) : 0;
}

/** Six dots, a hidden input that takes the keyboard, and a keypad for the mouse. Calls back at six digits. */
function PinPad({ label, onDone, disabled, resetKey }: { label: string; onDone: (pin: string) => void; disabled: boolean; resetKey: number }) {
  const [v, setV] = useState("");
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => setV(""), [resetKey]);
  useEffect(() => {
    if (!disabled) input.current?.focus();
  }, [disabled, resetKey]);

  const set = (next: string) => {
    if (disabled) return;
    const pin = next.replace(/\D/g, "").slice(0, PIN_LEN);
    setV(pin);
    if (pin.length === PIN_LEN) onDone(pin);
  };
  const key = (k: string) => (
    <button type="button" className="lk-key" disabled={disabled} aria-label={k} tabIndex={-1} onMouseDown={(e) => e.preventDefault()} onClick={() => set(v + k)}>
      {k}
    </button>
  );

  return (
    <div className="lk-pin" onClick={() => input.current?.focus()}>
      <input
        ref={input}
        className="lk-hidden"
        type="password"
        inputMode="numeric"
        autoComplete="off"
        maxLength={PIN_LEN}
        aria-label={label}
        value={v}
        disabled={disabled}
        onChange={(e) => set(e.target.value)}
      />
      <div className="lk-dots" aria-hidden="true">
        {Array.from({ length: PIN_LEN }, (_, i) => (
          <i key={i} className={i < v.length ? "on" : ""} />
        ))}
      </div>
      <div className="lk-keys">
        {["1", "2", "3", "4", "5", "6", "7", "8", "9"].map((k) => (
          <span key={k}>{key(k)}</span>
        ))}
        <span />
        <span>{key("0")}</span>
        <span>
          <button type="button" className="lk-key" disabled={disabled || !v} aria-label="Delete" tabIndex={-1} onMouseDown={(e) => e.preventDefault()} onClick={() => set(v.slice(0, -1))}>
            <Icon name="back" />
          </button>
        </span>
      </div>
    </div>
  );
}

function Passphrase({ onDone, disabled, resetKey, action }: { onDone: (s: string) => void; disabled: boolean; resetKey: number; action: string }) {
  const [v, setV] = useState("");
  const [show, setShow] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => setV(""), [resetKey]);
  useEffect(() => {
    if (!disabled) input.current?.focus();
  }, [disabled, resetKey]);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (v && !disabled) onDone(v);
  };
  return (
    <form className="lk-form" onSubmit={submit}>
      <div className="lk-pw">
        <input ref={input} className="lk-field" type={show ? "text" : "password"} autoComplete="off" autoCapitalize="off" autoCorrect="off" spellCheck={false} aria-label="Passphrase" placeholder="Passphrase" value={v} disabled={disabled} onChange={(e) => setV(e.target.value)} />
        <button type="button" className="lk-eye" aria-pressed={show} onClick={() => setShow(!show)}>
          {show ? "Hide" : "Show"}
        </button>
      </div>
      <button className="lk-primary" disabled={disabled || !v}>
        {action}
      </button>
    </form>
  );
}

/** Setup, step by step: kind, then the secret, then the same secret again. */
function Setup() {
  const [kind, setKind] = useState<SecretKind>("pin");
  const [first, setFirst] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [n, setN] = useState(0);
  const reset = (e = "") => (setFirst(null), setError(e), setN((x) => x + 1));

  const finish = async (secret: string) => {
    setBusy(true);
    setError("");
    try {
      await setup(secret);
    } catch (e) {
      reset(msg(e));
    } finally {
      setBusy(false);
    }
  };
  const chosen = (secret: string) => {
    const p = problem(secret);
    if (p) return reset(p);
    setError("");
    setFirst(secret);
    setN((x) => x + 1);
  };
  const confirmed = (secret: string) => (secret === first ? void finish(secret) : reset("Those didn’t match. Start again."));

  return (
    <>
      <h1 className="lk-h">Lock Threadix</h1>
      <p className="lk-sub">{first === null ? "Choose how you unlock it. There is no way to recover a forgotten PIN or passphrase." : "Enter it once more to confirm."}</p>
      {first === null && (
        <Segmented<SecretKind> label="Lock type" value={kind} onChange={(k) => (setKind(k), reset())} options={[{ value: "pin", label: "6-digit PIN" }, { value: "passphrase", label: "Passphrase" }]} />
      )}
      {kind === "pin" ? (
        <PinPad label={first === null ? "Choose a PIN" : "Confirm your PIN"} disabled={busy} resetKey={n} onDone={first === null ? chosen : confirmed} />
      ) : (
        <Passphrase disabled={busy} resetKey={n} action={first === null ? "Continue" : busy ? "Creating…" : "Create lock"} onDone={first === null ? chosen : confirmed} />
      )}
      <p className="lk-hint">{RULE_TEXT}</p>
      <Status error={error} busy={busy} />
    </>
  );
}

function Status({ error, busy, children }: { error: string; busy: boolean; children?: ReactNode }) {
  return (
    <div className="lk-status" role="alert" aria-live="polite">
      {busy ? <span className="lk-busy">Checking…</span> : error ? <span className="lk-err">{error}</span> : children}
    </div>
  );
}

function Unlock({ kind }: { kind: SecretKind }) {
  const reason = useLock((s) => s.reason);
  const wait = useCountdown();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [n, setN] = useState(0);

  const submit = async (secret: string) => {
    setBusy(true);
    setError("");
    try {
      await unlock(secret);
    } catch (e) {
      setError(msg(e));
      setN((x) => x + 1);
    } finally {
      setBusy(false);
    }
  };
  const locked = wait > 0;

  return (
    <>
      <h1 className="lk-h">{reason ? "Locked" : "Welcome back"}</h1>
      <p className="lk-sub">{reason === "idle" ? "Locked after a period of inactivity." : kind === "pin" ? "Enter your PIN." : "Enter your passphrase."}</p>
      {kind === "pin" ? <PinPad label="PIN" disabled={busy || locked} resetKey={n} onDone={submit} /> : <Passphrase disabled={busy || locked} resetKey={n} action="Unlock" onDone={submit} />}
      <Status error={locked ? "" : error} busy={busy}>
        {locked && (
          <span className="lk-err">
            Too many attempts. Try again in <b className="lk-clock">{clock(wait)}</b>.
          </span>
        )}
      </Status>
    </>
  );
}

function Fatal({ text }: { text: string }) {
  return (
    <>
      <h1 className="lk-h">Can’t open the lock</h1>
      <p className="lk-sub lk-err">{text}</p>
      <div className="lk-row">
        <button className="btn" onClick={() => void refresh()}>Try again</button>
        <button className="btn" onClick={() => call("app_quit")}>Quit</button>
      </div>
    </>
  );
}

/** The whole-window lock screen. Everything it needs works while the app is locked. */
export function LockScreen() {
  const status = useLock((s) => s.status);
  const fatal = useLock((s) => s.fatal);
  return (
    <div className="lk-root" onKeyDown={(e) => e.stopPropagation()} onKeyUp={(e) => e.stopPropagation()}>
      <WindowBar />
      <main className="lk-main">
        <div className="lk-card">
          <div className="lk-badge">
            <Padlock />
          </div>
          {fatal ? <Fatal text={fatal} /> : !status ? null : !status.configured ? <Setup /> : <Unlock kind={status.kind ?? "pin"} />}
        </div>
        {status && !status.configured && !fatal && <p className="lk-foot">You choose this once. Threadix asks for it every time it starts or locks.</p>}
      </main>
    </div>
  );
}
