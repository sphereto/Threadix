import { useState } from "preact/hooks";
import type { Session } from "../../lib/api";

interface Props {
  sessions: Session[];
  activeId: string | null;
  shownIds: Set<string>;
  onSelect: (id: string) => void;
  onRename: (id: string, title: string) => void;
  onRemove: (id: string) => void;
  onAdd: () => void;
}

export function TabStrip({ sessions, activeId, shownIds, onSelect, onRename, onRemove, onAdd }: Props) {
  const [editing, setEditing] = useState<string | null>(null);
  const [confirming, setConfirming] = useState<string | null>(null);

  return (
    <nav class="tabs" aria-label="Sessions">
      {sessions.map((s) => (
        <div key={s.id} class={`tab${s.id === activeId ? " active" : ""}${shownIds.has(s.id) ? " shown" : ""}`}>
          {editing === s.id ? (
            <input
              autofocus
              aria-label="Session name"
              defaultValue={s.title}
              onBlur={(e) => {
                onRename(s.id, e.currentTarget.value);
                setEditing(null);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter") e.currentTarget.blur();
                if (e.key === "Escape") setEditing(null);
              }}
            />
          ) : (
            <button class="title" title="Double-click to rename" onClick={() => onSelect(s.id)} onDblClick={() => setEditing(s.id)}>
              {s.title}
            </button>
          )}
          <button
            class={`x${confirming === s.id ? " confirm" : ""}`}
            aria-label={confirming === s.id ? `Confirm closing ${s.title}` : `Close ${s.title}`}
            title={confirming === s.id ? "Click again to close and forget this session" : "Close"}
            onBlur={() => setConfirming(null)}
            onClick={() => {
              if (confirming === s.id) {
                setConfirming(null);
                onRemove(s.id);
              } else setConfirming(s.id);
            }}
          >
            {confirming === s.id ? "Close?" : "×"}
          </button>
        </div>
      ))}
      <button class="ghost" aria-label="New session" title="New session" onClick={onAdd}>
        +
      </button>
    </nav>
  );
}
