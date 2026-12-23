import { useLayoutEffect, useRef } from "react";
import { PagePanel } from "../features/status/PagePanel";
import { IS_TAURI } from "../lib/tauri";
import { registerSlot } from "../state/native";
import { usePageShot } from "../state/pageshot";

/**
 * An empty rectangle the React layout reserves for a native webview. The native
 * view manager measures it and positions the real web page exactly on top.
 */
export function NativeSlot({ label, className = "", note }: { label: string; className?: string; note?: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const shot = usePageShot((s) => (s.label === label ? s.src : null));
  useLayoutEffect(() => registerSlot(label, ref.current!), [label]);
  return (
    <div ref={ref} className={`native-slot ${className}`} data-label={label}>
      <PagePanel label={label} />
      {shot && <img className="page-shot" src={shot} alt="" />}
      {!IS_TAURI && (
        <div style={{ position: "absolute", inset: 0, display: "grid", placeItems: "center", color: "var(--tx3)", fontSize: 12, fontFamily: "var(--font-mono)" }}>
          {note ?? "native web view · runs inside the Tauri window"}
        </div>
      )}
    </div>
  );
}
