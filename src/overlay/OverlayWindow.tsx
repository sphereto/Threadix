import { useEffect, useRef, useState } from "react";
import { call, on } from "../lib/tauri";
import type { OverlayView } from "../state/overlay";
import { OverlayContent } from "./OverlayContent";

/** Root of the popout window: shows whatever the main window asked for, then reveals itself. */
export function OverlayWindow() {
  const count = useRef(0);
  const [shown, setShown] = useState<{ view: OverlayView; payload?: any; n: number } | null>(null);

  useEffect(() => {
    let un: (() => void) | undefined;
    void on<{ view: OverlayView; payload?: any }>("overlay://show", (m) => setShown({ view: m.view, payload: m.payload, n: ++count.current })).then((u) => (un = u));
    let unclear: (() => void) | undefined;
    void on("overlay://clear", () => setShown(null)).then((u) => (unclear = u));
    const esc = (e: KeyboardEvent) => e.key === "Escape" && void call("overlay_close");
    window.addEventListener("keydown", esc);
    window.addEventListener("contextmenu", (e) => e.preventDefault());
    return () => {
      un?.();
      unclear?.();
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
    <div
      className="ov"
      key={shown.n}
      // around the panel the window is see-through: a press there is a press outside
      onPointerDown={(e) => e.target === e.currentTarget && void call("overlay_close")}
    >
      <OverlayContent view={shown.view} payload={shown.payload} />
    </div>
  ) : null;
}
