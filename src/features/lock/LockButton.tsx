import { lockNow, useLock } from "./state";

/** A ready-made toolbar button (same look as the other icon buttons) for T03 to place. */
export function LockButton() {
  const configured = useLock((s) => !!s.status?.configured);
  return (
    <button className="ib" title="Lock (Ctrl+Shift+L)" aria-label="Lock Threadix" disabled={!configured} onClick={() => void lockNow()}>
      <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <rect x="5" y="11" width="14" height="9" rx="2.5" />
        <path d="M8 11V8a4 4 0 0 1 8 0v3" />
      </svg>
    </button>
  );
}
