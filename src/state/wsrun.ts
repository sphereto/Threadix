import { call } from "../lib/tauri";
import type { Workspace } from "../lib/ws-types";
import { toast } from "../features/panes/toast";
import { useApp } from "./app-ref";
import { createRunner } from "./wsync";

const runner = createRunner<Workspace>(
  (cmd, args) => call<Workspace>(cmd, args),
  (w) => useApp.getState().applyWorkspace(w),
);

/** Run a workspace command in order. Throws what the backend said when it refuses. */
export const runWs = runner.run;

/** Same, but tells the person instead of throwing. Resolves null when the command failed. */
export async function tryWs(cmd: string, args?: Record<string, unknown>): Promise<Workspace | null> {
  try {
    return await runner.run(cmd, args);
  } catch (e) {
    toast(e);
    return null;
  }
}
