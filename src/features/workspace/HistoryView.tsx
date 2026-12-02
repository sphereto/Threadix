import { useEffect, useState } from "preact/hooks";
import { api, type HistoryEntry } from "../../lib/api";

interface Props {
  onOpen: (url: string) => void;
  onDone: () => void;
}

const when = (secs: number) => new Date(secs * 1000).toLocaleString();

export function HistoryView({ onOpen, onDone }: Props) {
  const [query, setQuery] = useState("");
  const [entries, setEntries] = useState<HistoryEntry[]>([]);
  const [confirmClear, setConfirmClear] = useState(false);

  const load = (q: string) => api.searchHistory(q, 200).then(setEntries, () => setEntries([]));

  // Search as you type, a moment after the last key.
  useEffect(() => {
    const t = setTimeout(() => void load(query), 150);
    return () => clearTimeout(t);
  }, [query]);

  return (
    <div class="settings">
      <div class="settings-head">
        <h1>History</h1>
        <button class="primary" onClick={onDone}>Done</button>
      </div>
      <p class="muted">Pages opened in shared tabs. Isolated tabs never record anything. It is stored encrypted and wiped when you clear it.</p>
      <input aria-label="Search history" placeholder="Search history" autofocus value={query} onInput={(e) => setQuery(e.currentTarget.value)} />
      <ul class="history">
        {entries.map((e) => (
          <li key={e.url}>
            <button class="ghost entry" onClick={() => onOpen(e.url)} title={e.url}>
              <span class="t">{e.title || e.url}</span>
              <span class="muted u">{e.url}</span>
            </button>
            <span class="muted when">{when(e.last_visit)}</span>
            <button
              class="ghost"
              aria-label={`Remove ${e.title || e.url} from history`}
              onClick={() => {
                void api.removeHistory(e.url).then(() => load(query));
              }}
            >
              ×
            </button>
          </li>
        ))}
        {entries.length === 0 && <li class="muted empty">{query ? "No matches." : "Nothing here yet."}</li>}
      </ul>
      <div class="row">
        <button
          disabled={entries.length === 0 && !query}
          onBlur={() => setConfirmClear(false)}
          onClick={() => {
            if (!confirmClear) return setConfirmClear(true);
            setConfirmClear(false);
            void api.clearHistory().then(() => load(query));
          }}
        >
          {confirmClear ? "Click again to clear all history" : "Clear all history"}
        </button>
      </div>
    </div>
  );
}
