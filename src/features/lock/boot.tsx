import { createRoot } from "react-dom/client";
import { call } from "../../lib/tauri";
import { LockScreen } from "./LockScreen";
import { refresh, useLock, watchLock } from "./state";

/**
 * Call this first in `boot()` (src/main.tsx), before anything reads settings or saved state.
 * While locked, the backend refuses those reads, so the app cannot start until it is unlocked.
 * Shows the lock screen on its own, resolves once unlocked, then gets out of the way.
 */
export async function whenUnlocked(): Promise<void> {
  await watchLock();
  if ((await refresh())?.unlocked) return;

  const root = createRoot(document.getElementById("root")!);
  root.render(<LockScreen />);
  // The window starts hidden and is normally shown by the app after its first paint.
  void (document.fonts?.ready ?? Promise.resolve()).then(() => call("app_ready"));
  await new Promise<void>((resolve) => {
    const stop = useLock.subscribe((s) => {
      if (s.status?.unlocked) {
        stop();
        resolve();
      }
    });
  });
  root.unmount();
}

/**
 * For the popout window, which loads at app start while the app is still locked: wait without
 * drawing anything. There is no "unlocked" event, so ask (`security_status` is allowed while locked).
 */
export async function untilUnlocked(): Promise<void> {
  while (!(await call<{ unlocked: boolean }>("security_status").catch(() => null))?.unlocked) {
    await new Promise((r) => setTimeout(r, 300));
  }
}
