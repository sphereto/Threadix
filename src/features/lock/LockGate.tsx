import { useEffect, useLayoutEffect, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { LockScreen } from "./LockScreen";
import { lockNow, refresh, useLock, watchLock } from "./state";

/**
 * Wraps the whole app. While locked it covers everything with the lock screen and makes the app
 * underneath inert (no focus, no clicks, no keyboard shortcuts). The backend does the real work:
 * it refuses every command and hides the native page views, which paint above this screen.
 *
 * "Locked" is the default: until the backend has answered, the app is covered.
 */
export function LockGate({ children }: { children: ReactNode }) {
  const locked = useLock((s) => !s.status?.unlocked);

  useEffect(() => {
    void watchLock().then(refresh);
  }, []);

  // Nothing underneath can take focus or be clicked while locked.
  useLayoutEffect(() => {
    const root = document.getElementById("root");
    if (!root) return;
    root.inert = locked;
    if (locked && root.contains(document.activeElement)) (document.activeElement as HTMLElement).blur();
    return () => {
      root.inert = false;
    };
  }, [locked]);

  // The app's own shortcuts are registered on `window`. While locked, stop keys before they get there
  // (keys typed into the lock screen are stopped by the lock screen itself).
  useEffect(() => {
    if (!locked) return;
    const stop = (e: KeyboardEvent) => {
      if (!(e.target instanceof Element && e.target.closest(".lk-root"))) e.stopPropagation();
    };
    window.addEventListener("keydown", stop, true);
    return () => window.removeEventListener("keydown", stop, true);
  }, [locked]);

  // Ctrl+Shift+L locks (when the browser chrome has focus; a page that has focus doesn't forward it).
  useEffect(() => {
    if (locked) return;
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "l") {
        e.preventDefault();
        void lockNow().catch(() => undefined); // not set up yet (browser mock only): nothing to lock
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [locked]);

  return (
    <>
      {children}
      {locked && createPortal(<LockScreen />, document.body)}
    </>
  );
}
