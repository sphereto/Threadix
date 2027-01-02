// Latin subsets only: keeps the installer small. Other scripts fall back to system fonts.
import { initPageMenu } from "./state/pagemenu";
import { initPageDialog } from "./state/pagedialog";
import { configureMonitor, initMonitor } from "./state/monitor";
import { initFocus } from "./state/focus";
import { record } from "./lib/timing";
import "@fontsource/geist-sans/latin-400.css";
import "@fontsource/geist-sans/latin-500.css";
import "@fontsource/geist-sans/latin-600.css";
import "@fontsource/geist-mono/latin-400.css";
import "@fontsource/geist-mono/latin-500.css";
import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/chrome.css";
import "./styles/controls.css";
import "./styles/newtab.css";
import "./styles/settings.css";
import "./styles/downloads.css";
import "./styles/panes.css";
import "./styles/overlay.css";
import "./styles/focus.css";

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { OverlayWindow } from "./overlay/OverlayWindow";
import { closeWindow } from "./state/leave";
import { IS_TAURI, call, on, surfaceName } from "./lib/tauri";
import { runCommand } from "./state/commands";
import { hydrateDownloads, useDownloads } from "./state/downloads";
import { initNative } from "./state/native";
import { loadHome } from "./state/home";
import { initOverlayEvents } from "./state/overlay";
import { useProfileView, type ProfileView } from "./features/panes/ProfileMenu";
import { openExtension } from "./pages/ExtensionsPage";
import { toast } from "./features/panes/toast";
import { followUpdates, initUpdates, restartToUpdate } from "./state/update";
import { hydrateSettings, useSettings } from "./state/settings";
import { readSaved } from "./state/saved";
import { startPersistence, useApp, type Persisted } from "./state/store";
import { retryDownload } from "./state/commands";
import { providerById } from "./lib/providers";
import { lockNow, untilUnlocked, whenUnlocked } from "./features/lock";
import type { Workspace } from "./lib/ws-types";
import { planLegacyImport } from "./features/panes/model";
import { ensureSessionForUrl } from "./state/sessions";
import { tryWs } from "./state/wsrun";

/**
 * Once, the first time the sessions interface starts: bring over the tabs and workstation providers of the M1
 * interface (kv `app`), then honour "start on a new tab". Never touches a workspace that is already in use.
 */
async function firstRun(saved: Partial<Persisted> | null, ws: Workspace, startup: "restore" | "newtab" | "page") {
  const app = useApp.getState();
  if (!app.legacyImported) {
    const plan = planLegacyImport(saved, ws, { tabs: startup === "restore" });
    if (plan) {
      const ids: string[] = [];
      for (const url of plan.tabs) {
        const w = await tryWs("tab_open", { input: url, activate: false });
        if (w) ids.push(w.tabs[w.tabs.length - 1].id);
      }
      for (const pid of plan.providers) {
        const p = providerById(pid);
        if (p) await tryWs("isolated_add", { name: p.name, input: p.url, color: p.color });
      }
      if (ids.length) {
        await tryWs("tab_activate", { id: ids[plan.active >= 0 ? plan.active : 0] });
        await tryWs("tab_close", { id: ws.tabs[0].id }); // the blank tab a fresh workspace starts with
      }
    }
    useApp.setState({ legacyImported: true });
  }
  if (startup !== "restore" && !useApp.getState().tabs.every((t) => t.kind === "newtab")) await useApp.getState().startFresh();
  const home = useSettings.getState().startUrl.trim();
  if (startup === "page" && home) useApp.getState().openAddress(home, true); // it may be typed without https://
}

async function boot() {
  const surface = surfaceName();
  if (!IS_TAURI) await import("./lib/mock");
  document.documentElement.classList.toggle("overlay", surface === "overlay");
  // Reading settings or saved state fails while locked, so wait for the lock first.
  if (surface === "overlay") await untilUnlocked();
  else await whenUnlocked();
  await Promise.all([hydrateSettings(), hydrateDownloads()]);
  const root = createRoot(document.getElementById("root")!);

  if (surface === "overlay") {
    root.render(<OverlayWindow />);
    void followUpdates();
    return;
  }

  void loadHome();
  const { saved, keep } = await readSaved((key) => call<string | null>("kv_get", { key }), (key, value) => call("kv_set", { key, value }));
  const ws = await call<Workspace>("ws_get");
  useApp.getState().init(saved, ws);
  // starting empty and then saving would replace your bookmarks and history with nothing
  if (keep) startPersistence();
  else toast("Your bookmarks and history could not be read, so nothing will be saved until you restart Threadix.", 20_000);
  await initNative();
  await firstRun(saved, ws, useSettings.getState().startup);

  // popout actions that need the browser (tabs, navigation) come back as events
  record("App ready", performance.now()); // since the page began to load
  initMonitor();
  configureMonitor();
  await initFocus();
  initPageMenu();
  void initUpdates();
  initPageDialog();
  await on("app://closing", () => void closeWindow());
  await initOverlayEvents((action, data) => {
    const s = useApp.getState();
    switch (action) {
      case "bookmark.remove": return s.removeBookmark(String(data));
      case "bookmark.folder": {
        const { id, folder } = data as { id: string; folder: string };
        return useApp.setState((st) => ({ bookmarks: st.bookmarks.map((b) => (b.id === id ? { ...b, folder: folder || undefined } : b)) }));
      }
      case "download.retry": return retryDownload(String(data));
      case "profile.switch": return void tryWs("profile_switch", { id: String(data) });
      case "profile.view": return useProfileView.setState({ view: data as ProfileView });
      case "extension.open": {
        const button = document.querySelector<HTMLElement>(".ext-btn");
        return button ? void openExtension(String(data), false, button).catch(toast) : undefined;
      }
      case "update.restart": return restartToUpdate();
      case "lock.now": return void lockNow();
      case "ws.add": return void ensureSessionForUrl(String(data));
      default: return runCommand(action, data);
    }
  });

  // finished / failed downloads become notifications
  const seen = new Map(useDownloads.getState().items.map((d) => [d.id, d.state]));
  useDownloads.subscribe((st) => {
    for (const d of st.items) {
      const prev = seen.get(d.id);
      seen.set(d.id, d.state);
      if (prev === "progress" && d.state === "done") useApp.getState().notify({ title: `Downloaded ${d.name}`, kind: "download", href: "threadix://downloads" });
      if (prev === "progress" && d.state === "failed") useApp.getState().notify({ title: `Download failed: ${d.name}`, kind: "error", href: "threadix://downloads" });
    }
  });

  root.render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
}

void boot();
