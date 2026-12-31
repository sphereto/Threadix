import { isObserved, repeatCommand } from "./lib/keys";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { FindBar } from "./components/FindBar";
import { useEffect } from "react";
import { MotionRoot } from "./lib/motion";
import { IS_TAURI, call, on } from "./lib/tauri";
import { Welcome } from "./features/flow/Welcome";
import { LockGate, useLock } from "./features/lock";
import { toast } from "./features/panes/toast";
import { StorageBanner } from "./features/status/StorageBanner";
import { PermissionPrompt } from "./overlay/PermissionPrompt";
import { Content } from "./components/Content";
import { Toolbar } from "./components/Toolbar";
import { TitleBar } from "./components/TitleBar";
import { OverlayContent } from "./overlay/OverlayContent";
import { matchShortcut, runCommand } from "./state/commands";
import { closeOverlay } from "./state/overlay";
import { tabLabel } from "./state/native";
import { useApp } from "./state/store";
import { LeaveDialog } from "./components/LeaveDialog";

/** T02: the lock wraps the whole app. */
export default function App() {
  return (
    <ErrorBoundary>
      <MotionRoot>
        <LockGate>
          <Browser />
        </LockGate>
      </MotionRoot>
    </ErrorBoundary>
  );
}

function Browser() {
  const scrim = useApp((s) => s.blockers.includes("omnibox"));
  const mock = useApp((s) => s.mockOverlay);

  const unlocked = useLock((s) => !!s.status?.unlocked);
  // Pinned tabs are never paused or unloaded, so mail and chat keep their unread counts.
  const pinned = useApp((s) => s.tabs.filter((t) => t.pinned).map((t) => tabLabel(t.id)).join(" "));
  useEffect(() => {
    void call("power_keep_awake", { labels: pinned ? pinned.split(" ") : [] }).catch(() => {});
  }, [pinned, unlocked]);

  // Web addresses Windows asked Threadix to open (it may be the default browser).
  useEffect(() => {
    if (!unlocked) return;
    const take = () =>
      void call<string[]>("take_links")
        .then((links) => links?.forEach((u) => useApp.getState().openUrl(u, { newTab: true })))
        .catch(() => {});
    take();
    let off: (() => void) | undefined;
    let live = true;
    void on("app://links", take).then((f) => (live ? (off = f) : f()));
    return () => {
      live = false;
      off?.();
    };
  }, [unlocked]);

  // A portable copy without a password can be read by anyone who has the drive: say so once.
  const open = useLock((s) => s.status?.unlocked && !s.status.protected);
  useEffect(() => {
    if (!open) return;
    void call<{ portable?: boolean }>("app_info")
      .then((i) => i?.portable && toast("No password: anyone with this drive can read your data. Set one in Settings.", 9000))
      .catch(() => {});
  }, [open]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      // typing with an input method, a key another part already handled, or AltGr (Ctrl+Alt on many layouts)
      if (e.defaultPrevented || e.isComposing || e.getModifierState?.("AltGraph")) return;
      const cmd = matchShortcut(e);
      if (!cmd || isObserved(cmd)) return; // Esc here belongs to the menu or box that has it
      e.preventDefault();
      const run = e.repeat ? repeatCommand(cmd) : cmd; // a held key runs once, as in Chrome
      if (run) runCommand(run);
    };
    // The browser UI is not a web page: no native context menu except in text fields.
    const onCtx = (e: MouseEvent) => {
      const t = e.target as HTMLElement;
      if (!t.closest("input, textarea")) e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("contextmenu", onCtx);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("contextmenu", onCtx);
    };
  }, []);

  // "Time online": count 15 s ticks while the window is focused
  useEffect(() => {
    const id = setInterval(() => {
      if (useApp.getState().online && !document.hidden) useApp.getState().addUsage(15, 0);
    }, 15_000);
    return () => clearInterval(id);
  }, []);

  // Reveal the (initially hidden) window once fonts are in and the first React commit is done.
  // (Not requestAnimationFrame: a hidden window never runs it.)
  useEffect(() => {
    void (document.fonts?.ready ?? Promise.resolve()).then(() => call("app_ready"));
  }, []);

  // Full screen (F11, or a video's full-screen button) is the page alone, as in Chrome. The engine
  // puts the window in full screen for a video; this takes the toolbars out of the way.
  useEffect(() => {
    if (!IS_TAURI) return;
    let live = true;
    const check = () =>
      void import("@tauri-apps/api/window")
        .then(({ getCurrentWindow }) => getCurrentWindow().isFullscreen())
        .then((full) => live && document.documentElement.toggleAttribute("data-fullscreen", full))
        .catch(() => {});
    window.addEventListener("resize", check);
    check();
    return () => {
      live = false;
      window.removeEventListener("resize", check);
    };
  }, []);

  return (
    <div className="app" onPointerDown={() => mock && closeOverlay()}>
      <Welcome />
      <TitleBar />
      <Toolbar />
      <FindBar />
      <LeaveDialog />
      <StorageBanner />
      <PermissionPrompt />
      <div className="content">
        <Content />
      </div>
      {scrim && <div className="scrim" onMouseDown={(e) => (e.preventDefault(), (document.activeElement as HTMLElement)?.blur())} />}
      {!IS_TAURI && mock && (
        <div
          className="ov mock-ov"
          style={{ position: "absolute", left: mock.x, top: mock.y, width: mock.view === "bookmark" ? 232 : mock.view === "profiles" ? 268 : 412, height: mock.view === "bookmark" ? 210 : mock.view === "settings" ? 394 : 440, zIndex: 90 }}
          onPointerDown={(e) => e.stopPropagation()}
        >
          <OverlayContent view={mock.view as never} payload={mock.payload as never} />
        </div>
      )}
    </div>
  );
}
