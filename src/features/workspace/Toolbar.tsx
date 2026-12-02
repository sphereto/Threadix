import { useEffect, useRef, useState } from "preact/hooks";
import type { Layout, Nav } from "../../lib/api";

interface Props {
  url: string;
  adding: boolean;
  hasActive: boolean;
  canBack: boolean;
  canForward: boolean;
  layout: Layout;
  error: string;
  focusTick: number;
  settingsOpen: boolean;
  onSettings: () => void;
  historyOpen: boolean;
  onHistory: () => void;
  isolated: boolean;
  onIsolated: (isolated: boolean) => void;
  toast: { text: string; onClick?: () => void } | null;
  onNav: (n: Nav) => void;
  onSubmit: (value: string) => void;
  onCancelAdd: () => void;
  onLayout: (l: Layout) => void;
  onLock: () => void;
  onQuit: () => void;
}

const LAYOUTS: { id: Layout; label: string; title: string }[] = [
  { id: "single", label: "1", title: "One session" },
  { id: "split2", label: "2", title: "Two side by side" },
  { id: "split3", label: "3", title: "Three side by side" },
];

export function Toolbar(p: Props) {
  const [value, setValue] = useState(p.url);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => setValue(p.adding ? "https://" : p.url), [p.url, p.adding]);
  // Ctrl+T / Ctrl+L, or opening the "new session" row, put the cursor in the address bar.
  useEffect(() => {
    if (p.focusTick > 0 || p.adding) input.current?.focus();
  }, [p.focusTick, p.adding]);

  return (
    <header class="toolbar">
      <button class="ghost" aria-label="Back" title="Back" disabled={!p.canBack} onClick={() => p.onNav("back")}>←</button>
      <button class="ghost" aria-label="Forward" title="Forward" disabled={!p.canForward} onClick={() => p.onNav("forward")}>→</button>
      <button class="ghost" aria-label="Reload" title="Reload" disabled={!p.hasActive} onClick={() => p.onNav("reload")}>⟳</button>
      <form
        class="address"
        onSubmit={(e) => {
          e.preventDefault();
          p.onSubmit(value);
        }}
      >
        <input
          style="width:100%"
          aria-label={p.adding ? "Address of the new session" : "Address"}
          spellcheck={false}
          placeholder="Search or enter address"
          ref={input}
          value={value}
          disabled={!p.hasActive && !p.adding}
          onInput={(e) => setValue(e.currentTarget.value)}
          onKeyDown={(e) => e.key === "Escape" && p.adding && p.onCancelAdd()}
          onFocus={(e) => e.currentTarget.select()}
        />
      </form>
      {p.adding && (
        <div class="seg" role="group" aria-label="Session type">
          <button
            type="button"
            class={!p.isolated ? "on" : ""}
            aria-pressed={!p.isolated}
            title="Shared: like tabs in one browser. Logins, cache and history are shared with other shared tabs."
            onClick={() => p.onIsolated(false)}
          >
            Shared
          </button>
          <button
            type="button"
            class={p.isolated ? "on" : ""}
            aria-pressed={p.isolated}
            title="Isolated: its own logins and storage. Use it for a second account on the same site."
            onClick={() => p.onIsolated(true)}
          >
            Isolated
          </button>
        </div>
      )}
      <div class="error" role="alert">{p.error}</div>
      {p.toast && (
        <button class="ghost toast" onClick={p.toast.onClick} title={p.toast.text}>
          {p.toast.text}
        </button>
      )}
      <span class="sep" />
      <div class="seg" role="group" aria-label="Layout">
        {LAYOUTS.map((l) => (
          <button key={l.id} class={p.layout === l.id ? "on" : ""} aria-pressed={p.layout === l.id} title={l.title} onClick={() => p.onLayout(l.id)}>
            {l.label}
          </button>
        ))}
      </div>
      <span class="sep" />
      <button class={p.historyOpen ? "on" : ""} aria-pressed={p.historyOpen} title="History (Ctrl+H)" onClick={p.onHistory}>History</button>
      <button class={p.settingsOpen ? "on" : ""} aria-pressed={p.settingsOpen} onClick={p.onSettings}>Settings</button>
      <button onClick={p.onLock} title="Lock (Ctrl+Shift+L)">Lock</button>
      <button class="ghost" onClick={p.onQuit} title="Lock and quit">Quit</button>
    </header>
  );
}
