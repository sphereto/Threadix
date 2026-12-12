/**
 * Stand-in for the workspace commands until thread T6 adds the Rust ones. It runs in the real app and
 * in the browser mock, so the sessions interface works after T3 is merged. T6 deletes this file.
 * Panes do NOT have separate logins until then.
 */
import type { Isolated, Workspace, WsTab } from "./ws-types";
import { resolveInput } from "./url";
import type { EngineId } from "../types";

type IO = (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
const NEWTAB = "threadix://newtab";
const MAX = { tabs: 60, profiles: 8, isolated: 12 /* per profile */, panes: 6 };
const id = () => Math.random().toString(36).slice(2, 10);

export function localWorkspace(io: IO): Record<string, (args: any) => Promise<Workspace>> {
  let ws: Workspace | null = null;

  async function toUrl(input: string): Promise<string> {
    const s = (await io("settings_get")) as { searchEngine?: EngineId } | undefined;
    const r = resolveInput(input, s?.searchEngine ?? "duckduckgo");
    if (!r) return NEWTAB;
    return r.type === "internal" ? `threadix://${r.kind}` : r.url;
  }
  const webUrl = async (input: string) => {
    const url = await toUrl(input);
    if (!/^https?:\/\//i.test(url)) throw "An isolated session needs a web address";
    return url;
  };
  const newTab = (url = NEWTAB): WsTab => ({ id: id(), url, title: "" });

  /** Always at least one tab and one profile; every session is in a profile; open panes are from the shown one. */
  function tidy(w: Workspace) {
    if (!w.tabs.length) w.tabs.push(newTab());
    if (!w.profiles.length) w.profiles.push({ id: id(), name: "Profile 1" });
    const known = new Set(w.profiles.map((p) => p.id));
    if (!known.has(w.activeProfile)) w.activeProfile = w.profiles[0].id;
    for (const s of w.isolated) if (!known.has(s.profileId)) s.profileId = w.profiles[0].id;
    if (!w.tabs.some((t) => t.id === w.activeTab)) w.activeTab = w.tabs[0].id;
    w.panes = w.panes.filter((p) => w.isolated.some((s) => s.id === p && s.profileId === w.activeProfile)).slice(0, MAX.panes);
    w.weights = Object.fromEntries(
      Object.entries(w.weights).filter(([k, v]) => v > 0 && (k === "tab" || w.isolated.some((s) => s.id === k))),
    );
  }

  async function load(): Promise<Workspace> {
    if (ws) return ws;
    const raw = (await io("kv_get", { key: "workspace" })) as string | null | undefined;
    let saved: Partial<Workspace> = {};
    try {
      saved = raw ? JSON.parse(raw) : {};
    } catch {
      /* damaged: start fresh */
    }
    ws = { tabs: [], activeTab: null, isolated: [], profiles: [], activeProfile: "", panes: [], weights: {}, ...saved };
    tidy(ws);
    return ws;
  }

  const command = (change: (w: Workspace, a: any) => unknown) => async (args: any) => {
    const w = await load();
    await change(w, args ?? {});
    tidy(w);
    await io("kv_set", { key: "workspace", value: JSON.stringify(w) });
    return structuredClone(w);
  };
  const move = <T extends { id: string }>(list: T[], key: string, to: number) => {
    const i = list.findIndex((x) => x.id === key);
    if (i < 0) return;
    const [item] = list.splice(i, 1);
    list.splice(Math.max(0, Math.min(to, list.length)), 0, item);
  };

  return {
    ws_get: command(() => {}),
    tab_open: command(async (w, a) => {
      if (w.tabs.length >= MAX.tabs) throw "Too many tabs are open";
      const t = newTab(await toUrl(a.input ?? ""));
      w.tabs.push(t);
      if (a.activate) {
        w.activeTab = t.id;
        w.panes = []; // showing a tab closes the sessions
      }
    }),
    tab_close: command((w, a) => {
      const i = w.tabs.findIndex((t) => t.id === a.id);
      if (i < 0) return;
      w.tabs.splice(i, 1);
      if (w.activeTab === a.id) w.activeTab = (w.tabs[i] ?? w.tabs[i - 1])?.id ?? null;
    }),
    tab_activate: command((w, a) => {
      w.activeTab = a.id;
      w.panes = [];
    }),
    tab_move: command((w, a) => move(w.tabs, a.id, a.to)),
    tab_update: command((w, a) => {
      const t = w.tabs.find((x) => x.id === a.id);
      if (t) Object.assign(t, a.url ? { url: a.url } : {}, a.title ? { title: a.title } : {});
    }),
    isolated_add: command(async (w, a) => {
      if (w.isolated.filter((s) => s.profileId === w.activeProfile).length >= MAX.isolated) throw "This profile is full (12 sessions)";
      const url = await webUrl(a.input);
      const s: Isolated = { id: id(), name: a.name?.trim() || new URL(url).hostname, url, color: a.color || null, profileId: w.activeProfile };
      w.isolated.push(s);
    }),
    isolated_edit: command(async (w, a) => {
      const s = w.isolated.find((x) => x.id === a.id);
      if (!s) return;
      const e = a.edit ?? {};
      if (e.url) s.url = await webUrl(e.url);
      if (e.name?.trim()) s.name = e.name.trim();
      if (e.color !== undefined) s.color = e.color || null;
    }),
    isolated_remove: command((w, a) => void (w.isolated = w.isolated.filter((s) => s.id !== a.id))),
    // `to` is the position among the sessions of the same profile, as shown on the toolbar
    isolated_move: command((w, a) => {
      const s = w.isolated.find((x) => x.id === a.id);
      if (!s) return;
      const group = w.isolated.filter((x) => x.profileId === s.profileId);
      move(group, a.id, a.to);
      let next = 0;
      w.isolated = w.isolated.map((x) => (x.profileId === s.profileId ? group[next++] : x));
    }),
    profile_add: command((w, a) => {
      if (w.profiles.length >= MAX.profiles) throw "At most 8 profiles";
      const p = { id: id(), name: a.name?.trim().slice(0, 40) || `Profile ${w.profiles.length + 1}` };
      w.profiles.push(p);
      w.activeProfile = p.id;
      w.panes = [];
    }),
    profile_rename: command((w, a) => {
      const p = w.profiles.find((x) => x.id === a.id);
      if (p && a.name?.trim()) p.name = a.name.trim().slice(0, 40);
    }),
    profile_remove: command((w, a) => {
      if (w.profiles.length < 2) throw "The last profile cannot be deleted";
      w.profiles = w.profiles.filter((p) => p.id !== a.id);
      w.isolated = w.isolated.filter((s) => s.profileId !== a.id);
    }),
    profile_switch: command((w, a) => {
      if (a.id === w.activeProfile || !w.profiles.some((p) => p.id === a.id)) return;
      w.activeProfile = a.id;
      w.panes = []; // a profile always starts with its sessions closed
    }),
    pane_toggle: command((w, a) => {
      if (w.panes.includes(a.id)) w.panes = w.panes.filter((p) => p !== a.id);
      else if (w.panes.length >= MAX.panes) throw "At most 6 panes can be open at once";
      else w.panes.push(a.id);
    }),
    pane_weights_set: command((w, a) => void (w.weights = { ...a.weights })),
  };
}
