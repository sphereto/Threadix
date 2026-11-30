import { useEffect, useState } from "preact/hooks";
import { api, ApiError, type Diagnostics } from "../../lib/api";

const IDLE_CHOICES = [
  { minutes: 0, label: "Never" },
  { minutes: 10, label: "After 10 minutes" },
  { minutes: 30, label: "After 30 minutes" },
  { minutes: 60, label: "After 1 hour" },
];

export function SettingsView({ onDone }: { onDone: () => void }) {
  const [idle, setIdle] = useState(0);
  const [diag, setDiag] = useState<Diagnostics | null>(null);
  const [oldSecret, setOldSecret] = useState("");
  const [newSecret, setNewSecret] = useState("");
  const [again, setAgain] = useState("");
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    api.getSettings().then((s) => setIdle(s.idle_unload_minutes), () => {});
    api.getDiagnostics().then(setDiag, () => {});
  }, []);

  async function change(e: Event) {
    e.preventDefault();
    if (newSecret !== again) return setMsg({ ok: false, text: "The two new entries don’t match." });
    setBusy(true);
    try {
      await api.changeSecret(oldSecret, newSecret);
      setMsg({ ok: true, text: "Changed. Use the new one next time you unlock." });
      setOldSecret("");
      setNewSecret("");
      setAgain("");
    } catch (err) {
      setMsg({ ok: false, text: err instanceof ApiError ? err.message : String(err) });
    } finally {
      setBusy(false);
    }
  }

  return (
    <div class="settings">
      <div class="settings-head">
        <h1>Settings</h1>
        <button class="primary" onClick={onDone}>Done</button>
      </div>

      <section>
        <h2>PIN or passphrase</h2>
        <form onSubmit={change}>
          <input type="password" autocomplete="off" aria-label="Current" placeholder="Current" value={oldSecret} onInput={(e) => setOldSecret(e.currentTarget.value)} />
          <input type="password" autocomplete="off" aria-label="New" placeholder="New (6-digit PIN or 12+ characters)" value={newSecret} onInput={(e) => setNewSecret(e.currentTarget.value)} />
          <input type="password" autocomplete="off" aria-label="Repeat new" placeholder="Repeat new" value={again} onInput={(e) => setAgain(e.currentTarget.value)} />
          <button type="submit" disabled={busy || !oldSecret || !newSecret}>{busy ? "Working…" : "Change"}</button>
          {msg && <div class={msg.ok ? "muted" : "error"} role="alert">{msg.text}</div>}
        </form>
      </section>

      <section>
        <h2>Free memory</h2>
        <p class="muted">Unload sessions that stay hidden. They reload when you open them again, so an answer still being written is lost.</p>
        <select
          aria-label="Unload hidden sessions"
          value={idle}
          onChange={(e) => {
            const m = Number(e.currentTarget.value);
            setIdle(m);
            void api.setIdleUnload(m);
          }}
        >
          {IDLE_CHOICES.map((c) => (
            <option key={c.minutes} value={c.minutes}>{c.label}</option>
          ))}
        </select>
      </section>

      <section>
        <h2>About</h2>
        {diag ? (
          <dl>
            <dt>Version</dt><dd>{diag.version} ({diag.edition})</dd>
            <dt>WebView</dt><dd>{diag.webview}</dd>
            <dt>Data folder</dt><dd class="path">{diag.data_dir}</dd>
          </dl>
        ) : null}
        <div class="row">
          <button onClick={() => void api.openPath("data")}>Open data folder</button>
          <button onClick={() => void api.openPath("logs")}>Open logs</button>
        </div>
        <p class="muted">Threadix by Sphereto · MIT licence</p>
      </section>
    </div>
  );
}
