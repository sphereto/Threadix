// "Leave this page?" before closing a tab or the window. Closing a page view does not run the page's own
// warning, so the page is asked first whether it would have shown one.
import { create } from "zustand";
import { call } from "../lib/tauri";
import { hasView, paneLabel, tabLabel } from "./native";
import { usePageShot } from "./pageshot";
import { inSessions, useApp } from "./store";

interface Question {
  title: string;
  /** closing the window, not a tab */
  quit?: boolean;
  /** how many other pages would lose something too */
  others?: number;
  answer(leave: boolean): void;
}

export const useLeave = create<{ asking: Question | null }>(() => ({ asking: null }));

/** Tabs being asked about, so that pressing Ctrl+W again does not close behind the question. */
const busy = new Set<string>();

/** One question at a time; the next waits for the answer. */
let line: Promise<unknown> = Promise.resolve();
function inLine<T>(ask: () => Promise<T>): Promise<T> {
  const result = line.then(ask);
  line = result.catch(() => {});
  return result;
}

const unsaved = (label: string) => call<boolean>("view_unsaved", { label }).catch(() => false);

async function ask(q: Omit<Question, "answer">, label: string | null): Promise<boolean> {
  if (label) await usePageShot.getState().take(label); // a still picture behind the question
  await call("ui_focus").catch(() => {});
  const leave = await new Promise<boolean>((answer) => {
    useLeave.setState({ asking: { ...q, answer } });
    useApp.getState().setBlocker("leave", true);
  });
  useLeave.setState({ asking: null });
  useApp.getState().setBlocker("leave", false);
  return leave;
}

/** True when the tab may close. */
export async function confirmClose(id: string): Promise<boolean> {
  const tab = useApp.getState().tabs.find((t) => t.id === id);
  if (!tab || tab.kind !== "web" || !hasView(tabLabel(id))) return true;
  if (busy.has(id)) return false;
  busy.add(id);
  try {
    if (!(await unsaved(tabLabel(id)))) return true;
    return await inLine(async () => {
      useApp.getState().activate(id); // show the page in question
      await new Promise((r) => setTimeout(r, 80));
      return ask({ title: tab.title }, tabLabel(id));
    });
  } finally {
    busy.delete(id);
  }
}

/** The window was asked to close (app.rs waits for the first answer, and closes without one). */
export async function closeWindow() {
  if (useLeave.getState().asking?.quit) return;
  await call("app_closing", { asking: true }).catch(() => {});
  const s = useApp.getState();
  const pages = [
    ...s.tabs.filter((t) => t.kind === "web").map((t) => ({ label: tabLabel(t.id), title: t.title })),
    ...s.ws.isolated.map((x) => ({ label: paneLabel(x.id), title: s.paneLive[x.id]?.title ?? x.name })),
  ].filter((p) => hasView(p.label));
  // a page that does not answer cannot hold the window open
  const late = new Promise<boolean>((r) => setTimeout(() => r(false), 1000));
  const lost = (await Promise.all(pages.map(async (p) => ((await Promise.race([unsaved(p.label), late])) ? p : null)))).filter((p) => p !== null);
  if (!lost.length) return void call("app_quit");
  const here = inSessions(s) ? null : tabLabel(s.activeId);
  const shown = here && hasView(here) ? here : null;
  const leave = await inLine(() => ask({ title: lost[0].title, others: lost.length - 1, quit: true }, shown));
  if (leave) void call("app_quit");
  else void call("app_closing", { asking: false }).catch(() => {});
}
