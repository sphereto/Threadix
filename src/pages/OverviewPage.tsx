import { Icon } from "../components/Icon";
import { PageHead } from "../components/List";
import { internalUrlFor } from "../lib/url";
import { PAGES, SETTINGS_LINKS } from "../lib/pages";
import { useApp } from "../state/store";
import type { TabKind } from "../types";

const ORDER = ["newtab", "history", "downloads", "extensions", "settings", "workstation"] as const satisfies readonly TabKind[];

export function OverviewPage() {
  const go = (kind: (typeof ORDER)[number]) => {
    const s = useApp.getState();
    if (kind === "newtab") void s.newTab();
    else if (kind === "workstation") void s.openWorkstation();
    else s.openInternal(kind);
  };
  return (
    <main className="pg dlpg">
      <div className="ct">
        <PageHead title="Overview" />
        <div className="ov-grid">
          {ORDER.map((k) => (
            <button key={k} className="ov-c" onClick={() => go(k)}>
              <Icon name={PAGES[k].icon} />
              <b>{PAGES[k].title}</b>
              <span>{PAGES[k].hint}</span>
              <small>{internalUrlFor(k) || "threadix://newtab"}</small>
            </button>
          ))}
        </div>
        <div className="sec2">Settings</div>
        <div className="ov-grid small">
          {SETTINGS_LINKS.map((l) => (
            <button key={l.section} className="btn" onClick={() => useApp.getState().openInternal("settings", l.section)}>
              <Icon name={l.icon} /> {l.title}
            </button>
          ))}
        </div>
      </div>
    </main>
  );
}
