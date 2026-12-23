import { create } from "zustand";
import { call, on } from "../../lib/tauri";
import type { SecretKind } from "./rules";

/** `docs/plan/CONTRACT.md`, "Security (T2)". */
export interface LockStatus {
  configured: boolean;
  unlocked: boolean;
  kind: SecretKind | null;
  failedAttempts: number;
  retryAfterSecs: number | null;
  /** A password guards the app. False when it opens by itself. */
  protected: boolean;
}

export type LockReason = "user" | "idle";

interface LockState {
  /** `null` until the backend has answered. The interface treats that as locked. */
  status: LockStatus | null;
  /** The backend could not read the lock file. The app stays shut. */
  fatal: string | null;
  /** Wall-clock milliseconds at which another try is allowed. */
  retryAt: number | null;
  /** Why the app was just locked, shown once on the lock screen. */
  reason: LockReason | null;
}

export const useLock = create<LockState>(() => ({ status: null, fatal: null, retryAt: null, reason: null }));

/** Secrets and errors never go through here as anything but plain strings; nothing is logged. */
const message = (e: unknown) => (typeof e === "string" ? e : e instanceof Error ? e.message : "Something went wrong.");

function apply(status: LockStatus) {
  useLock.setState({
    status,
    fatal: null,
    retryAt: status.retryAfterSecs ? Date.now() + status.retryAfterSecs * 1000 : null,
  });
}

export async function refresh(): Promise<LockStatus | null> {
  try {
    const s = await call<LockStatus>("security_status");
    apply(s);
    return s;
  } catch (e) {
    useLock.setState({ status: null, fatal: message(e) });
    return null;
  }
}

/** Resolves when unlocked; rejects with a readable message. A wrong secret also refreshes the delay. */
export async function unlock(secret: string): Promise<void> {
  try {
    apply(await call<LockStatus>("security_unlock", { secret }));
    useLock.setState({ reason: null });
  } catch (e) {
    await refresh();
    throw new Error(message(e));
  }
}

/** First run. The app is unlocked afterwards. */
export async function setup(secret: string): Promise<void> {
  try {
    apply(await call<LockStatus>("security_setup", { secret }));
    useLock.setState({ reason: null });
  } catch (e) {
    throw new Error(message(e));
  }
}

export async function changeSecret(old: string, next: string): Promise<void> {
  try {
    await call("security_change_secret", { old, new: next });
  } catch (e) {
    await refresh();
    throw new Error(message(e));
  }
  await refresh();
}

/** The lock button. */
export async function lockNow(): Promise<void> {
  await call("security_lock");
  markLocked("user");
}

function markLocked(reason: LockReason) {
  useLock.setState((s) => ({ reason, status: s.status ? { ...s.status, unlocked: false } : s.status }));
  void refresh();
}

let wired = false;
/** Listen for the backend locking by itself (idle timer, another surface) and for stray "locked" errors. */
export async function watchLock() {
  if (wired) return;
  wired = true;
  await on<{ reason?: LockReason }>("security://locked", (p) => markLocked(p?.reason ?? "user"));
  // Fail-safe: if the backend says "locked" to anything, the interface is out of step. Re-sync, and
  // keep these expected rejections out of the console.
  window.addEventListener("unhandledrejection", (e) => {
    if (e.reason === "locked" || (e.reason instanceof Error && e.reason.message === "locked")) {
      e.preventDefault();
      void refresh();
    }
  });
}
