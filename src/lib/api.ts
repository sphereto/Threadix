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
export type Isolation = "shared" | "isolated";
export type SearchEngine = "duckduckgo" | "google" | "bing" | "brave";
export interface Resolved {
  kind: "navigate" | "search";
  url: string;
}
export interface Session {
  id: string;
  title: string;
  url: string;
  isolation: Isolation;
}
export interface IsolatedSession {
  id: string;
  name: string;
  url: string;
  color: string | null;
}
export interface Tab {
  id: string;
  url: string;
  title: string;
}
export interface Workspace {
  version: number;
  isolated: IsolatedSession[];
  tabs: Tab[];
  active_tab: string | null;
  /** Isolated session ids toggled open, left to right after the tab's page. */
  panes: string[];
  /** Relative widths keyed by "tab" or an isolated session id. */
  weights: Record<string, number>;
}
export interface IsolatedEdit {
  name?: string;
  url?: string;
  /** "#rrggbb"; an empty string clears it. */
  color?: string;
}
export type DownloadState = "downloading" | "done" | "failed";
export interface DownloadItem {
  id: string;
  url: string;
  fileName: string;
  host: string;
  path: string | null;
  state: DownloadState;
  size: number | null;
  /** Unix epoch, milliseconds. */
  startedAt: number;
}
export interface Stats {
  trackersBlocked: number;
  uptimeSecs: number;
  memoryMb: number | null;
  version: string;
  downloadDir: string | null;
}
export type PopoutKind = "menu" | "downloads" | "settings";
export interface HistoryEntry {
  url: string;
  title: string;
  last_visit: number;
  visits: number;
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
  | { action: "new_tab" | "focus_address" | "next_tab" | "prev_tab" | "lock" | "history" }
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
  addSession: (title: string, input: string, isolated: boolean) => call<Session>("add_session", { title, input, isolated }),
  workspaceGet: () => call<Workspace>("workspace_get"),
  tabOpen: (input: string, activate: boolean) => call<{ tab: Tab; workspace: Workspace }>("tab_open", { input, activate }),
  tabClose: (id: string) => call<Workspace>("tab_close", { id }),
  tabActivate: (id: string) => call<Workspace>("tab_activate", { id }),
  tabMove: (id: string, to: number) => call<Workspace>("tab_move", { id, to }),
  isolatedAdd: (name: string, input: string, color?: string) => call<Workspace>("isolated_add", { name, input, color: color ?? null }),
  isolatedEdit: (id: string, edit: IsolatedEdit) => call<Workspace>("isolated_edit", { id, edit }),
  isolatedRemove: (id: string) => call<Workspace>("isolated_remove", { id }),
  isolatedMove: (id: string, to: number) => call<Workspace>("isolated_move", { id, to }),
  paneToggle: (id: string) => call<Workspace>("pane_toggle", { id }),
  paneWeightsSet: (weights: Record<string, number>) => call<void>("pane_weights_set", { weights }),
  stateGet: (key: string) => call<unknown>("state_get", { key }),
  stateSet: (key: string, value: unknown) => call<void>("state_set", { key, value }),
  stateRemove: (key: string) => call<void>("state_remove", { key }),
  downloadsList: () => call<DownloadItem[]>("downloads_list"),
  downloadsClear: () => call<void>("downloads_clear"),
  downloadsRemove: (id: string) => call<void>("downloads_remove", { id }),
  downloadsReveal: (id: string) => call<void>("downloads_reveal", { id }),
  downloadsOpen: (id: string) => call<void>("downloads_open", { id }),
  downloadsOpenFolder: () => call<void>("downloads_open_folder"),
  popoutOpen: (kind: PopoutKind, chromeHeight?: number) => call<void>("popout_open", { kind, chromeHeight: chromeHeight ?? null }),
  popoutClose: (kind: PopoutKind) => call<void>("popout_close", { kind }),
  windowMinimize: () => call<void>("window_minimize"),
  windowToggleMaximize: () => call<void>("window_toggle_maximize"),
  windowClose: () => call<void>("window_close"),
  getStats: () => call<Stats>("get_stats"),
  focusTick: (day: string) => call<Record<string, number>>("focus_tick", { day }),
  focusGet: () => call<Record<string, number>>("focus_get"),
  resolveAddress: (input: string) => call<Resolved>("resolve_address", { input }),
  setSearchEngine: (engine: SearchEngine) => call<void>("set_search_engine", { engine }),
  searchHistory: (query: string, limit: number) => call<HistoryEntry[]>("search_history", { query, limit }),
  removeHistory: (url: string) => call<void>("remove_history_entry", { url }),
  clearHistory: () => call<void>("clear_history"),
  setRecordHistory: (on: boolean) => call<void>("set_record_history", { on }),
  removeSession: (id: string) => call<void>("remove_session", { id }),
  renameSession: (id: string, title: string) => call<void>("rename_session", { id, title }),
  navigate: (id: string, input: string) => call<Resolved>("navigate", { id, input }),
  sessionNav: (id: string, action: Nav) => call<void>("session_nav", { id, action }),
  setLayout: (layout: Layout) => call<void>("set_layout", { layout }),
  setFrames: (frames: Frame[]) => call<void>("set_frames", { frames }),
  sessionRetry: (id: string) => call<void>("session_retry", { id }),
  focusSession: (id: string) => call<void>("focus_session", { id }),
  getSettings: () => call<{ idle_unload_minutes: number; suspend_after_minutes: number; auto_lock_minutes: number; record_history: boolean; search_engine: SearchEngine }>("get_settings"),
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
export interface PageFlags {
  id: string;
  can_back: boolean;
  can_forward: boolean;
  playing_audio: boolean;
}
export const onTitle = (fn: (e: { id: string; title: string }) => void): Promise<UnlistenFn> =>
  listen<{ id: string; title: string }>("session-title", (e) => fn(e.payload));
export const onFlags = (fn: (e: PageFlags) => void): Promise<UnlistenFn> =>
  listen<PageFlags>("session-flags", (e) => fn(e.payload));
export const onDownloads = (fn: (items: DownloadItem[]) => void): Promise<UnlistenFn> =>
  listen<DownloadItem[]>("downloads-changed", (e) => fn(e.payload));
