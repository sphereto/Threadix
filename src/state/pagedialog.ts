import { call } from "../lib/tauri";
import { hostOf } from "../lib/url";
import { openOverlay, useOverlay } from "./overlay";
import { useApp } from "./app-ref";

export interface PageDialog {
  id: number;
  /** the page that asks */
  label?: string;
  /** its site, filled in here */
  from?: string;
  kind: "alert" | "confirm" | "prompt" | "leave" | "auth" | "external";
  origin: string;
  message: string;
  value: string;
}

let waiting: number | null = null;

export function answerDialog(a: { id: number; ok: boolean; text?: string; secret?: string }) {
  if (waiting === a.id) waiting = null;
  void call("page_dialog_answer", { id: a.id, ok: a.ok, text: a.text ?? "", secret: a.secret ?? "" });
}

export async function showPageDialog(d: PageDialog) {
  // A second question never replaces an open one: a password must not end up in another site's box.
  if (waiting !== null) return void call("page_dialog_answer", { id: d.id, ok: false, text: "", secret: "" });
  waiting = d.id;
  const s = useApp.getState();
  const page = d.label?.startsWith("tab-") ? s.tabs.find((t) => `tab-${t.id}` === d.label)?.url : s.paneLive[d.label?.replace("pane-iso-", "") ?? ""]?.url;
  const from = hostOf(page ?? "");
  const rows = d.kind === "auth" ? 6 : d.kind === "prompt" ? 5 : 4;
  const anchor = { getBoundingClientRect: () => ({ right: (window.innerWidth + 400) / 2 - 16, bottom: 120 }) } as HTMLElement;
  if (useOverlay.getState().open) useOverlay.setState({ open: null });
  if (!(await openOverlay("dialog", anchor, { rows, data: { ...d, from } }))) answerDialog({ id: d.id, ok: false });
}

// Closed without an answer means Cancel, after giving an answer time to arrive first.
export function initPageDialog() {
  useOverlay.subscribe((s) => {
    if (s.open === "dialog") return;
    setTimeout(() => {
      if (waiting !== null && useOverlay.getState().open !== "dialog") answerDialog({ id: waiting, ok: false });
    }, 200);
  });
}
