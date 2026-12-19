import { logEvent } from "./monitor";
import { call, on } from "../lib/tauri";
import { tabLabel } from "./native";
import { useOverlay } from "./overlay";
import { useApp } from "./store";

let timer: ReturnType<typeof setTimeout> | undefined;
let seq = 0;

/**
 * Gives the keyboard to whatever is on screen: the page of a web tab, otherwise the app's own view.
 * The engine keeps the focus on the page you just left, even after it is hidden, so without this
 * the keys of an interface tab (Settings, History) go nowhere until you click it.
 */
export function focusActive(delay = 0) {
  clearTimeout(timer);
  const mine = ++seq;
  timer = setTimeout(() => void run(mine), delay);
}

async function run(mine: number) {
  if (useOverlay.getState().open) return; // a menu or pop-up has the keyboard
  if (document.querySelector(".lk-root")) return; // the lock screen looks after its own input
  const tab = useApp.getState().activeTab();
  // a page may not exist yet right after a tab is made, so ask again a little later
  for (const wait of [0, 120, 350]) {
    if (wait) await new Promise((r) => setTimeout(r, wait));
    if (mine !== seq) return; // something newer took over
    try {
      if (tab.kind === "web") await call("view_focus", { label: tabLabel(tab.id) });
      else if (!document.hasFocus() || wait) await call("ui_focus");
      return;
    } catch {
      /* the page is not there yet */
    }
  }
  logEvent("warn", "focus-failed", "The keyboard could not be given to the page or the app after three tries", { kind: tab.kind });
}

export async function initFocus() {
  let last = "";
  useApp.subscribe((s) => {
    const tab = s.tabs.find((t) => t.id === s.activeId);
    const now = `${s.activeId}:${tab?.kind}`;
    if (now !== last) {
      last = now;
      focusActive(30); // after the pages have been moved into place
    }
  });
  // the window came back (switching windows, restoring from the taskbar)
  await on("tauri://focus", () => focusActive(0));
  document.addEventListener("visibilitychange", () => document.visibilityState === "visible" && focusActive(0));
  // a menu, context menu or pop-up closed
  let wasOpen = false;
  useOverlay.subscribe((s) => {
    if (wasOpen && !s.open) focusActive(60);
    wasOpen = !!s.open;
  });
}
