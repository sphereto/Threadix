import { useRef } from "react";
import { LockButton, useLock } from "../features/lock";
import { ProfileMenu } from "../features/panes/ProfileMenu";
import { SessionChips } from "../features/panes/SessionChips";
import { Toast } from "../features/panes/ToastView";
import { isPrivate } from "../lib/private";
import { hostOf } from "../lib/url";
import type { PersonalData } from "../overlay/PersonalMenu";
import { inSessions, useApp } from "../state/store";
import { useDownloads, activeDownloads } from "../state/downloads";
import { openOverlay, useOverlay } from "../state/overlay";
import { useUpdate } from "../state/update";
import { Icon } from "./Icon";
import { Omnibox } from "./Omnibox";
import { AddExtension, ExtensionButton } from "./ExtensionButton";

export function Toolbar() {
  const loading = useApp((s) => (s.tabs.find((t) => t.id === s.activeId) ?? s.tabs[0]).loading);
  const downloads = useDownloads((s) => s.items);
  const open = useOverlay((s) => s.open);
  const dlRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLButtonElement>(null);
  const ready = useUpdate((s) => s.now?.step === "ready");
  const busy = activeDownloads(downloads).length > 0;

  return (
    <nav className="nav" aria-label="Browser toolbar">
      <ProfileMenu />
      <SessionChips />
      <Omnibox />
      <AddExtension />
      <button
        ref={dlRef}
        className={`ib dot-btn dl-btn${busy ? " busy" : ""}`}
        title="Downloads (Ctrl+J)"
        aria-label="Downloads"
        aria-expanded={open === "downloads"}
        style={open === "downloads" ? { background: "var(--s3)", color: "var(--tx)" } : undefined}
        onClick={() => void openOverlay("downloads", dlRef.current!)}
      >
        <Icon name="download" />
        {busy && <span className="dot" />}
      </button>
      <ExtensionButton />
      <LockButton />
      <button
        ref={menuRef}
        className="ib dot-btn"
        title={ready ? "Menu: an update is ready" : "Menu"}
        aria-label="Menu"
        aria-expanded={open === "settings"}
        style={open === "settings" ? { background: "var(--s3)", color: "var(--tx)" } : undefined}
        onClick={() => {
          const s = useApp.getState();
          const tab = s.activeTab();
          const host = tab.kind === "web" && !inSessions(s) ? hostOf(tab.url) : undefined;
          void openOverlay("settings", menuRef.current!, { data: { host, private: isPrivate(tab.id), guarded: !!useLock.getState().status?.protected, closed: s.closed.length > 0 } satisfies PersonalData });
        }}
      >
        <Icon name="dots" />
        {ready && <span className="dot" />}
      </button>
      <Toast />
      {loading && (
        <div className="load" aria-hidden="true">
          <i />
        </div>
      )}
    </nav>
  );
}
