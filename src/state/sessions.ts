/**
 * Isolated sessions (the chips) and panes. Every change goes through the workspace commands of
 * docs/plan/CONTRACT.md; the backend (until T6: src/lib/ws-local.ts) owns the rules and the limits.
 */
import { PROVIDERS, providerById, providerForUrl } from "../lib/providers";
import { hostOf } from "../lib/url";
import { cellKeys, equalWeights } from "../features/panes/layout";
import { LIMITS, moveItem, openSessions, profileSessions, sameSite } from "../features/panes/model";
import { toast } from "../features/panes/toast";
import { useApp } from "./app-ref";
import { navigateView, paneLabel } from "./native";
import { getSettings } from "./settings";
import { runWs, tryWs } from "./wsrun";

export interface SessionDef {
  name: string;
  /** address-bar style text; the backend resolves it */
  input: string;
  color?: string | null;
}

const LIMIT_TEXT = `At most ${LIMITS.panes} panes can be open at once. Close one first.`;

/** Add a session (a chip). Throws what the backend said. By default its pane opens too, if there is room. */
export async function addSession(def: SessionDef, open = true): Promise<string> {
  const before = new Set(useApp.getState().ws.isolated.map((s) => s.id));
  const w = await runWs("isolated_add", { name: def.name, input: def.input, ...(def.color ? { color: def.color } : {}) });
  const fresh = w.isolated.filter((s) => !before.has(s.id));
  const made = fresh[fresh.length - 1];
  if (!made) throw "The session could not be added.";
  if (open && !w.panes.includes(made.id)) {
    if (w.panes.length >= LIMITS.panes) toast(`Added ${made.name}. ${LIMIT_TEXT}`);
    else await tryWs("pane_toggle", { id: made.id });
  }
  nudgePrompt();
  return made.id;
}

/** Throws what the backend said. A changed address also reloads the pane if it is open. */
export async function editSession(id: string, edit: { name?: string; url?: string; color?: string | null }) {
  const w = await runWs("isolated_edit", { id, edit });
  const s = w.isolated.find((x) => x.id === id);
  if (s && edit.url) void navigateView(paneLabel(id), s.url);
}

export async function removeSession(id: string) {
  await tryWs("isolated_remove", { id });
}

/** Open or close a session's pane. Closing keeps the page loaded (hidden) so opening it again is instant. */
export async function togglePane(id: string) {
  const { ws } = useApp.getState();
  const opening = !ws.panes.includes(id);
  if (opening && ws.panes.length >= LIMITS.panes) return toast(LIMIT_TEXT);
  const w = await tryWs("pane_toggle", { id });
  if (w && opening) nudgePrompt();
}

/** Live reorder while dragging (nothing is sent), then one command when the drag ends. */
export function previewSessionMove(id: string, to: number) {
  useApp.setState((s) => {
    const group = moveItem(profileSessions(s.ws), id, to);
    let next = 0;
    return { ws: { ...s.ws, isolated: s.ws.isolated.map((x) => (x.profileId === s.ws.activeProfile ? group[next++] : x)) } };
  });
}
export async function commitSessionMove(id: string, from: number) {
  const to = profileSessions(useApp.getState().ws).findIndex((s) => s.id === id);
  if (to < 0 || to === from) return;
  await tryWs("isolated_move", { id, to });
}

/** Save pane widths: shown at once, then written once. Only ratios matter. */
export function setWeights(weights: Record<string, number>) {
  useApp.setState((s) => ({ ws: { ...s.ws, weights } }));
  void tryWs("pane_weights_set", { weights });
}
export function resetWeights() {
  const { ws } = useApp.getState();
  setWeights(equalWeights(cellKeys(openSessions(ws).map((s) => s.id))));
}

/** Ask the broadcast prompt to take keyboard focus. */
export function nudgePrompt() {
  useApp.setState((s) => ({ promptNonce: s.promptNonce + 1 }));
}

/**
 * "AI workstation": make sure the panes are open and the prompt is ready. First time, with no sessions yet,
 * it adds the first few well-known assistants (as many as Settings > default layout says). With `providerIds`
 * it adds and opens exactly those.
 */
export async function openWorkstation(providerIds?: string[]) {
  const s = useApp.getState();
  try {
    if (providerIds?.length) {
      for (const id of providerIds) {
        const p = providerById(id);
        if (p) await ensureSessionForUrl(p.url);
      }
    } else if (profileSessions(s.ws).length === 0) {
      for (const p of PROVIDERS.slice(0, getSettings().paneCount)) await addSession({ name: p.name, input: p.url, color: p.color }, true);
    } else if (s.ws.panes.length === 0) {
      for (const x of profileSessions(s.ws).slice(0, getSettings().paneCount)) await togglePane(x.id);
    }
  } catch (e) {
    toast(e);
  }
  nudgePrompt();
}

/** The chip for a site, adding it (and opening its pane) when there is none. Used by "add to workstation". */
export async function ensureSessionForUrl(url: string): Promise<string | null> {
  const { ws } = useApp.getState();
  const hit = profileSessions(ws).find((x) => sameSite(x.url, url));
  if (hit) {
    if (!ws.panes.includes(hit.id)) await togglePane(hit.id);
    return hit.id;
  }
  const p = providerForUrl(url);
  try {
    return await addSession({ name: p?.name ?? hostOf(url), input: url, color: p?.color }, true);
  } catch (e) {
    toast(e);
    return null;
  }
}
