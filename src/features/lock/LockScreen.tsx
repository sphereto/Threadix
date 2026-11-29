import { useEffect, useState } from "preact/hooks";
import { api, ApiError, type SecurityStatus } from "../../lib/api";

interface Props {
  status: SecurityStatus;
  notice: string | null;
  onDone: (warning: string | null) => void;
}

export function LockScreen({ status, notice, onDone }: Props) {
  const setup = !status.configured;
  const [secret, setSecret] = useState("");
  const [again, setAgain] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [wait, setWait] = useState(status.retry_after_secs ?? 0);

  useEffect(() => {
    if (wait <= 0) return;
    const t = setInterval(() => setWait((w) => Math.max(0, w - 1)), 1000);
    return () => clearInterval(t);
  }, [wait > 0]);

  async function submit(e: Event) {
    e.preventDefault();
    if (busy || wait > 0) return;
    if (setup && secret !== again) return setError("The two entries don't match.");
    setBusy(true);
    setError("");
    try {
      const out = setup ? await api.setupSecret(secret) : await api.unlock(secret);
      onDone(out.warning);
    } catch (err) {
      const e = err as ApiError;
      setSecret("");
      if (e.code === "locked_out" && e.retryAfterSecs) setWait(e.retryAfterSecs);
      setError(e.code === "wrong_secret" && e.attemptsLeft === 0 ? "Wrong. Further attempts will be delayed." : e.message);
    } finally {
      setBusy(false);
    }
  }

  const pin = status.kind === "pin";
  return (
    <main class="lock">
      <form class="lock-card" onSubmit={submit}>
        <h1>{setup ? "Protect Threadix" : "Threadix is locked"}</h1>
        {setup && <p class="muted">Choose a 6-digit PIN, or a passphrase of at least 12 characters (stronger if someone copies your drive).</p>}
        {notice && <p class="muted">{notice}</p>}
        <input
          type="password"
          autofocus
          aria-label={setup ? "New PIN or passphrase" : pin ? "PIN" : "Passphrase"}
          inputMode={pin ? "numeric" : "text"}
          autocomplete="off"
          value={secret}
          onInput={(e) => setSecret(e.currentTarget.value)}
        />
        {setup && (
          <input type="password" aria-label="Repeat" placeholder="Repeat" autocomplete="off" value={again} onInput={(e) => setAgain(e.currentTarget.value)} />
        )}
        <div class="error" role="alert">
          {wait > 0 ? `Too many attempts. Try again in ${wait}s.` : error}
        </div>
        <button class="primary" type="submit" disabled={busy || wait > 0 || secret.length === 0}>
          {busy ? "Working…" : setup ? "Set and open" : "Unlock"}
        </button>
      </form>
    </main>
  );
}
