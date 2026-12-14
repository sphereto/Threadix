import { useLayoutEffect, useRef } from "react";
import { PagePanel } from "../features/status/PagePanel";
import { IS_TAURI } from "../lib/tauri";
import { registerSlot } from "../state/native";

/**
 * An empty rectangle the React layout reserves for a native webview. The native
 * view manager measures it and positions the real web page exactly on top.
 */
export function NativeSlot({ label, className = "", note }: { label: string; className?: string; note?: string }) {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => registerSlot(label, ref.current!), [label]);
  return (
    <div ref={ref} className={`native-slot ${className}`} data-label={label}>
      <PagePanel label={label} />
      {!IS_TAURI && (
        <div style={{ position: "absolute", inset: 0, display: "grid", placeItems: "center", color: "var(--tx3)", fontSize: 12, fontFamily: "var(--font-mono)" }}>
          {note ?? "native web view · runs inside the Tauri window"}
        </div>
      )}
    </div>
  );
}
