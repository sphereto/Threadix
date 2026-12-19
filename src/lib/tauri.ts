/**
 * Bridge to the Rust backend. When the UI runs in a plain browser (`npm run dev`,
 * tests, screenshots) every call falls back to an in-memory mock, so the whole
 * interface can be developed and verified without the native shell.
 */
import { invoke } from "@tauri-apps/api/core";
import { emit as tauriEmit } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";

export const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
export const IS_MAC = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform);
export const IS_WIN = typeof navigator !== "undefined" && /Win/.test(navigator.platform);

type Handler = (payload: any) => void;
const bus = new Map<string, Set<Handler>>();

function busEmit(event: string, payload: unknown) {
  bus.get(event)?.forEach((h) => h(payload));
}

export function mockHandlers(): Record<string, (args: any) => unknown> {
  return mockImpl;
}
const mockImpl: Record<string, (args: any) => unknown> = {};

/** Set by the monitor: told when a command fails or takes long. */
export const callHooks: { failed?: (cmd: string, err: unknown, ms: number) => void; slow?: (cmd: string, ms: number) => void } = {};

export async function call<T = void>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (IS_TAURI) {
    const start = performance.now();
    try {
      const result = await invoke<T>(cmd, args);
      const ms = performance.now() - start;
      if (ms >= 500) callHooks.slow?.(cmd, ms);
      return result;
    } catch (err) {
      callHooks.failed?.(cmd, err, performance.now() - start);
      throw err;
    }
  }
  (window as unknown as { __txCalls?: unknown[] }).__txCalls?.push({ cmd, args });
  const fn = mockImpl[cmd];
  return (fn ? await fn(args ?? {}) : undefined) as T;
}

export async function on<T>(event: string, cb: (payload: T) => void): Promise<() => void> {
  if (IS_TAURI) {
    // Listen on THIS webview's own target. A bare `listen()` uses the catch-all target and would also
    // receive events addressed to the other webviews (the main UI and the popout would hear each other's).
    return getCurrentWebview().listen<T>(event, (e) => cb(e.payload));
  }
  if (!bus.has(event)) bus.set(event, new Set());
  bus.get(event)!.add(cb);
  return () => bus.get(event)?.delete(cb);
}

/** Broadcast to every UI surface (main chrome + popout overlay). */
export function emitApp(event: string, payload?: unknown) {
  if (IS_TAURI) void tauriEmit(event, payload);
  else busEmit(event, payload);
}

/** Dev/mock only: simulate a backend event. */
export function mockEmit(event: string, payload: unknown) {
  busEmit(event, payload);
}

export function surfaceName(): "main" | "overlay" {
  if (new URLSearchParams(location.search).has("overlay")) return "overlay";
  try {
    const internals = (window as any).__TAURI_INTERNALS__;
    if (internals?.metadata?.currentWebview?.label === "overlay") return "overlay";
  } catch {
    /* ignore */
  }
  return "main";
}
