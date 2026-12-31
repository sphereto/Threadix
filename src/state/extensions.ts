import { create } from "zustand";
import { call } from "../lib/tauri";

/** Mirrors `Item` and `Info` in src-tauri/src/extensions.rs. */
export interface Extension {
  name: string;
  title: string;
  version: string;
  description: string;
  icon: string | null;
  permissions: string[];
  sites: string[];
  popup: boolean;
  options: boolean;
  fromStore: boolean;
  on: boolean;
  running: boolean;
  waiting: boolean;
}
export interface ExtensionInfo {
  folder: string;
  items: Extension[];
  stray: string | null;
  waiting: boolean;
}

export const useExtensions = create<{ info: ExtensionInfo | null; busy: boolean }>(() => ({ info: null, busy: false }));

export async function loadExtensions() {
  try {
    useExtensions.setState({ info: await call<ExtensionInfo>("extensions_info") });
  } catch {
    // locked, or not ready: asked again when the page or the toolbar next needs it
  }
}

/** Runs one change and keeps the answer. Throws what went wrong, for the caller to show. */
export async function changeExtension(command: "extension_add" | "extension_set" | "extension_remove", args: Record<string, unknown>) {
  if (useExtensions.getState().busy) return;
  useExtensions.setState({ busy: true });
  try {
    useExtensions.setState({ info: await call<ExtensionInfo>(command, args) });
  } finally {
    useExtensions.setState({ busy: false });
  }
}
