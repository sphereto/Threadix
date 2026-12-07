import { useEffect, useState } from "react";
import { call, on } from "../lib/tauri";
import type { OverlayView } from "../state/overlay";
import { OverlayContent } from "./OverlayContent";

/** Root of the popout window: shows whatever the main window asked for, then reveals itself. */
export function OverlayWindow() {
  const [shown, setShown] = useState<{ view: OverlayView; payload?: any; n: number } | null>(null);

  useEffect(() => {
    let un: (() => void) | undefined;
    void on<{ view: OverlayView; payload?: any }>("overlay://show", (m) => setShown((p) => ({ view: m.view, payload: m.payload, n: (p?.n ?? 0) + 1 }))).then((u) => (un = u));
    const esc = (e: KeyboardEvent) => e.key === "Escape" && void call("overlay_close");
    window.addEventListener("keydown", esc);
    window.addEventListener("contextmenu", (e) => e.preventDefault());
    return () => {
      un?.();
      window.removeEventListener("keydown", esc);
    };
  }, []);

  // The window is hidden until we ask for it, and hidden webviews never run requestAnimationFrame
  // (WebKit and WebView2 both suspend it). A post-commit microtask is enough: React has already
  // updated the DOM by the time this effect runs, and the first paint happens when the window shows.
  useEffect(() => {
    if (!shown) return;
    void Promise.resolve().then(() => call("overlay_ready"));
  }, [shown]);

  return shown ? (
    <div className="ov" key={shown.n}>
      <OverlayContent view={shown.view} payload={shown.payload} />
    </div>
  ) : null;
}
