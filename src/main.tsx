// Latin subsets only: keeps the installer small. Other scripts fall back to system fonts.
import "@fontsource/geist-sans/latin-400.css";
import "@fontsource/geist-sans/latin-500.css";
import "@fontsource/geist-sans/latin-600.css";
import "@fontsource/geist-mono/latin-400.css";
import "@fontsource/geist-mono/latin-500.css";
import "@fontsource/instrument-serif/latin-400.css";
import "@fontsource/instrument-serif/latin-ext-400.css";
import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/chrome.css";
import "./styles/controls.css";
import "./styles/newtab.css";
import "./styles/settings.css";
import "./styles/downloads.css";
import "./styles/workstation.css";
import "./styles/overlay.css";

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { OverlayWindow } from "./overlay/OverlayWindow";
import { IS_TAURI, call, surfaceName } from "./lib/tauri";
import { runCommand } from "./state/commands";
import { hydrateDownloads, useDownloads } from "./state/downloads";
import { initNative } from "./state/native";
import { initOverlayEvents } from "./state/overlay";
import { hydrateSettings, useSettings } from "./state/settings";
import { startPersistence, useApp, type Persisted } from "./state/store";
import { retryDownload } from "./state/commands";
import { providerForUrl } from "./lib/providers";
import { untilUnlocked, whenUnlocked } from "./features/lock";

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
    return;
  }

  let saved: Partial<Persisted> | null = null;
  try {
    const raw = await call<string | null>("kv_get", { key: "app" });
    saved = raw ? JSON.parse(raw) : null;
  } catch {
    saved = null;
  }
  useApp.getState().init(saved, useSettings.getState().startup);
  startPersistence();
  await initNative();

  // popout actions that need the browser (tabs, navigation) come back as events
  await initOverlayEvents((action, data) => {
    const s = useApp.getState();
    switch (action) {
      case "bookmark.remove": return s.removeBookmark(String(data));
      case "download.retry": return retryDownload(String(data));
      case "ws.add": {
        const prov = providerForUrl(String(data));
        const ws = s.tabs.find((t) => t.kind === "workstation");
        if (!prov) return s.openWorkstation();
        if (!ws) return s.openWorkstation([prov.id]);
        s.activate(ws.id);
        if (!ws.ws?.panes.some((p) => p.provider === prov.id)) s.addPane(ws.id, prov.id);
        return;
      }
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
