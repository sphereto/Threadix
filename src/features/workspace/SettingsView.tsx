import { useEffect, useState } from "preact/hooks";
import { api, ApiError, type Diagnostics, type SearchEngine } from "../../lib/api";

const SUSPEND_CHOICES = [
  { minutes: 0, label: "Never" },
  { minutes: 5, label: "After 5 minutes" },
  { minutes: 10, label: "After 10 minutes" },
  { minutes: 30, label: "After 30 minutes" },
  { minutes: 60, label: "After 1 hour" },
];

const LOCK_CHOICES = [
  { minutes: 0, label: "Never" },
  { minutes: 5, label: "After 5 minutes" },
  { minutes: 15, label: "After 15 minutes" },
  { minutes: 30, label: "After 30 minutes" },
  { minutes: 60, label: "After 1 hour" },
];

const IDLE_CHOICES = [
  { minutes: 0, label: "Never" },
  { minutes: 10, label: "After 10 minutes" },
  { minutes: 30, label: "After 30 minutes" },
  { minutes: 60, label: "After 1 hour" },
];

export function SettingsView({ onDone }: { onDone: () => void }) {
  const [idle, setIdle] = useState(0);
  const [suspend, setSuspend] = useState(10);
  const [autoLock, setAutoLock] = useState(30);
  const [record, setRecord] = useState(true);
  const [engine, setEngine] = useState<SearchEngine>("duckduckgo");
  const [diag, setDiag] = useState<Diagnostics | null>(null);
  const [oldSecret, setOldSecret] = useState("");
  const [newSecret, setNewSecret] = useState("");
  const [again, setAgain] = useState("");
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [copied, setCopied] = useState<string | null>(null);

  useEffect(() => {
    api.getSettings().then(
      (s) => {
        setIdle(s.idle_unload_minutes);
        setSuspend(s.suspend_after_minutes);
        setAutoLock(s.auto_lock_minutes);
        setRecord(s.record_history);
        setEngine(s.search_engine);
      },
      () => {},
    );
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
        <h2>Search</h2>
        <p class="muted">Text typed in the address bar that isn’t a web address is searched with this engine.</p>
        <select
          aria-label="Search engine"
          value={engine}
          onChange={(e) => {
            const v = e.currentTarget.value as SearchEngine;
            setEngine(v);
            void api.setSearchEngine(v);
          }}
        >
          <option value="duckduckgo">DuckDuckGo</option>
          <option value="google">Google</option>
          <option value="bing">Bing</option>
          <option value="brave">Brave Search</option>
        </select>
      </section>

      <section>
        <h2>Shared and isolated tabs</h2>
        <p class="muted">
          Shared tabs behave like tabs in one browser: they share logins, cookies, cache and history, and
          use less memory together. An isolated tab has its own logins and storage and shares nothing, which suits a
          second account on the same site. Choose when you add a tab with +.
        </p>
        <label class="check">
          <input
            type="checkbox"
            checked={record}
            onChange={(e) => {
              setRecord(e.currentTarget.checked);
              void api.setRecordHistory(e.currentTarget.checked);
            }}
          />
          Remember pages opened in shared tabs (encrypted)
        </label>
      </section>

      <section>
        <h2>Auto-lock</h2>
        <p class="muted">Lock when you haven’t touched the keyboard or mouse for a while. Sessions close and their working data is wiped from this computer.</p>
        <select
          aria-label="Lock when idle"
          value={autoLock}
          onChange={(e) => {
            const m = Number(e.currentTarget.value);
            setAutoLock(m);
            void api.setAutoLock(m);
          }}
        >
          {LOCK_CHOICES.map((c) => (
            <option key={c.minutes} value={c.minutes}>{c.label}</option>
          ))}
        </select>
      </section>

      <section>
        <h2>Free memory</h2>
        <p class="muted">Hidden sessions always use less memory. You can also pause them after a while: they wake instantly when you open them, but an answer still being written stops while paused.</p>
        <label class="muted" for="suspend">Pause hidden sessions</label>
        <select
          id="suspend"
          value={suspend}
          onChange={(e) => {
            const m = Number(e.currentTarget.value);
            setSuspend(m);
            void api.setSuspendAfter(m);
          }}
        >
          {SUSPEND_CHOICES.map((c) => (
            <option key={c.minutes} value={c.minutes}>{c.label}</option>
          ))}
        </select>
        <p class="muted">Unloading frees the most memory, but the page reloads when you open it again, so unsaved text is lost.</p>
        <label class="muted" for="unload">Unload hidden sessions</label>
        <select
          id="unload"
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
          <button
            onClick={async () => {
              try {
                await navigator.clipboard.writeText(await api.getReport());
                setCopied("Copied. Paste it into your bug report.");
              } catch {
                setCopied("Couldn’t copy. Use Open logs instead.");
              }
            }}
          >
            Copy diagnostics
          </button>
        </div>
        {copied && <p class="muted" role="status">{copied}</p>}
        <p class="muted">Threadix by Sphereto · MIT licence</p>
      </section>
    </div>
  );
}
