// The only file that knows command names. Types mirror src-tauri/src (kept by hand; small on purpose).
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type SecretKind = "pin" | "passphrase";
export type Layout = "single" | "split2" | "split3";
export type Nav = "reload" | "back" | "forward";

export interface SecurityStatus {
  configured: boolean;
  unlocked: boolean;
  kind: SecretKind | null;
  failed_attempts: number;
  retry_after_secs: number | null;
}
export interface Session {
  id: string;
  title: string;
  url: string;
}
export interface WorkspaceView {
  sessions: Session[];
  layout: Layout;
  portable: boolean;
}
export interface Frame {
  id: string;
  x: number;
  y: number;
  w: number;
  h: number;
}
export interface Diagnostics {
  version: string;
  edition: "portable" | "installed";
  data_dir: string;
  webview: string;
}
export type PathTarget = "data" | "logs" | "downloads";
export type ShortcutEvent =
  | { action: "new_tab" | "focus_address" | "next_tab" | "prev_tab" | "lock" }
  | { action: "select_tab"; index: number };

export interface Outcome {
  warning: string | null;
}

export class ApiError extends Error {
  constructor(
    readonly code: string,
    message: string,
    readonly retryAfterSecs: number | null = null,
    readonly attemptsLeft: number | null = null,
  ) {
    super(message);
  }
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    const err = e as { code?: string; message?: string; retry_after_secs?: number; attempts_left?: number };
    if (err && typeof err === "object" && err.code) {
      throw new ApiError(err.code, err.message ?? "Something went wrong", err.retry_after_secs ?? null, err.attempts_left ?? null);
    }
    throw new ApiError("internal", String(e));
  }
}

export const api = {
  securityStatus: () => call<SecurityStatus>("security_status"),
  setupSecret: (secret: string) => call<Outcome>("setup_secret", { secret }),
  unlock: (secret: string) => call<Outcome>("unlock", { secret }),
  lock: () => call<Outcome>("lock"),
  lockAndQuit: () => call<void>("lock_and_quit"),
  getWorkspace: () => call<WorkspaceView>("get_workspace"),
  addSession: (title: string, url: string) => call<Session>("add_session", { title, url }),
  removeSession: (id: string) => call<void>("remove_session", { id }),
  renameSession: (id: string, title: string) => call<void>("rename_session", { id, title }),
  navigate: (id: string, url: string) => call<void>("navigate", { id, url }),
  sessionNav: (id: string, action: Nav) => call<void>("session_nav", { id, action }),
  setLayout: (layout: Layout) => call<void>("set_layout", { layout }),
  setFrames: (frames: Frame[]) => call<void>("set_frames", { frames }),
  sessionRetry: (id: string) => call<void>("session_retry", { id }),
  focusSession: (id: string) => call<void>("focus_session", { id }),
  getSettings: () => call<{ idle_unload_minutes: number; suspend_after_minutes: number; auto_lock_minutes: number }>("get_settings"),
  setAutoLock: (minutes: number) => call<void>("set_auto_lock", { minutes }),
  moveSession: (id: string, to: number) => call<void>("move_session", { id, to }),
  setSuspendAfter: (minutes: number) => call<void>("set_suspend_after", { minutes }),
  setIdleUnload: (minutes: number) => call<void>("set_idle_unload", { minutes }),
  changeSecret: (oldSecret: string, newSecret: string) => call<void>("change_secret", { old: oldSecret, new: newSecret }),
  getDiagnostics: () => call<Diagnostics>("get_diagnostics"),
  getReport: () => call<string>("get_report"),
  openPath: (target: PathTarget) => call<void>("open_path", { target }),
};

export interface PageEvent {
  id: string;
  url: string;
  loading: boolean;
}
export interface DownloadEvent {
  name: string;
  ok: boolean;
}
export const onPage = (fn: (e: PageEvent) => void): Promise<UnlistenFn> => listen<PageEvent>("session-page", (e) => fn(e.payload));
export const onDownload = (fn: (e: DownloadEvent) => void): Promise<UnlistenFn> =>
  listen<DownloadEvent>("download", (e) => fn(e.payload));
export const onSessionError = (fn: (e: { id: string; reason: string }) => void): Promise<UnlistenFn> =>
  listen<{ id: string; reason: string }>("session-error", (e) => fn(e.payload));
export const onShortcut = (fn: (e: ShortcutEvent) => void): Promise<UnlistenFn> =>
  listen<ShortcutEvent>("shortcut", (e) => fn(e.payload));
export const onVaultStatus = (fn: (ok: boolean) => void): Promise<UnlistenFn> =>
  listen<{ ok: boolean }>("vault-status", (e) => fn(e.payload.ok));
export const onAutoLocked = (fn: (warning: string | null) => void): Promise<UnlistenFn> =>
  listen<{ warning: string | null }>("auto-locked", (e) => fn(e.payload.warning));
