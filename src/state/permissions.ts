import { create } from "zustand";

/** The kinds a site can ask for, as the backend names them (CONTRACT.md, T8). */
export const KINDS = ["camera", "microphone", "geolocation", "notifications", "clipboard", "autoplay"] as const;
export type PermissionKind = (typeof KINDS)[number];
export type Decision = "allow" | "deny" | "ask";

export interface PermissionRequest {
  id: number;
  label: string;
  origin: string;
  kind: string;
}

export interface SiteChoice {
  origin: string;
  kind: string;
  decision: "allow" | "deny";
}

/** What the person is asked, e.g. "wants to use your camera". */
const WANTS: Record<string, string> = {
  camera: "use your camera",
  microphone: "use your microphone",
  geolocation: "know your location",
  notifications: "show notifications",
  clipboard: "read what you copied",
  autoplay: "play media automatically",
};

/** The name of a permission, e.g. "Camera". */
const NAMES: Record<string, string> = {
  camera: "Camera",
  microphone: "Microphone",
  geolocation: "Location",
  notifications: "Notifications",
  clipboard: "Clipboard",
  autoplay: "Autoplay",
};

export const kindName = (kind: string): string => NAMES[kind] ?? kind;

/** The site as a person reads it: the host, with a port or a plain-http marker only when it matters. */
export function siteName(origin: string): string {
  try {
    const u = new URL(origin);
    const secure = u.protocol === "https:";
    return `${secure ? "" : "http://"}${u.host}`;
  } catch {
    return origin;
  }
}

export function question(r: PermissionRequest): string {
  return `${siteName(r.origin)} wants to ${WANTS[r.kind] ?? "use " + r.kind}`;
}

/** Adds a request to the end of the queue; a number already in it is not added twice. */
export function enqueue(queue: PermissionRequest[], r: PermissionRequest): PermissionRequest[] {
  return queue.some((q) => q.id === r.id) ? queue : [...queue, r];
}

export function dequeue(queue: PermissionRequest[], id: number): PermissionRequest[] {
  return queue.filter((q) => q.id !== id);
}

/** Site choices in the order the settings page shows them: by site, then by kind. */
export function sortChoices(list: SiteChoice[]): SiteChoice[] {
  const order = (k: string) => {
    const i = (KINDS as readonly string[]).indexOf(k);
    return i < 0 ? KINDS.length : i;
  };
  return [...list].sort((a, b) => a.origin.localeCompare(b.origin) || order(a.kind) - order(b.kind));
}

export const usePermissionRequests = create<{
  queue: PermissionRequest[];
  add: (r: PermissionRequest) => void;
  remove: (id: number) => void;
  clear: () => void;
}>((set) => ({
  queue: [],
  add: (r) => set((s) => ({ queue: enqueue(s.queue, r) })),
  remove: (id) => set((s) => ({ queue: dequeue(s.queue, id) })),
  clear: () => set({ queue: [] }),
}));
