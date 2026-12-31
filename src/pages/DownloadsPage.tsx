import { useEffect, useMemo, useState } from "react";
import { toast } from "../features/panes/toast";
import { copyText } from "../lib/copy";
import { call } from "../lib/tauri";
import { dayGroup, fileCategory, type FileCategory } from "../lib/format";
import { DownloadRow } from "../components/DownloadRow";
import { Segmented } from "../components/Controls";
import { PageHead } from "../components/List";
import { Menu, MenuItem } from "../components/Menu";
import { Icon } from "../components/Icon";
import { retryDownload } from "../state/commands";
import { hydrateDownloads, useDownloads } from "../state/downloads";
import type { Download } from "../types";

const FILTERS: { id: "all" | FileCategory; label: string }[] = [
  { id: "all", label: "All" },
  { id: "documents", label: "Documents" },
  { id: "images", label: "Images" },
  { id: "media", label: "Audio and video" },
  { id: "archives", label: "Archives" },
  { id: "other", label: "Other" },
];

export function DownloadsPage() {
  const items = useDownloads((s) => s.items);
  const [filter, setFilter] = useState<"all" | FileCategory>("all");
  const [q, setQ] = useState("");
  const [menu, setMenu] = useState<string | null>(null);
  /** The download whose "Delete file" waits for a second press. */
  const [armed, setArmed] = useState<string | null>(null);
  const kinds = useMemo(() => new Set(items.map((d) => fileCategory(d.name))), [items]);
  const finished = items.some((d) => d.state !== "progress");

  // files can be moved or deleted outside Threadix: look again when the page opens and when you come back to it
  useEffect(() => {
    const look = () => void hydrateDownloads().catch(() => {});
    look();
    window.addEventListener("focus", look);
    return () => window.removeEventListener("focus", look);
  }, []);
  useEffect(() => setArmed(null), [menu]);

  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(null);
    window.addEventListener("pointerdown", close);
    return () => window.removeEventListener("pointerdown", close);
  }, [menu]);

  const groups = useMemo(() => {
    const ql = q.trim().toLowerCase();
    const list = items.filter((d) => (filter === "all" || fileCategory(d.name) === filter) && (!ql || d.name.toLowerCase().includes(ql) || d.host.toLowerCase().includes(ql)));
    const out: { label: string; items: Download[] }[] = [];
    for (const d of list) {
      const label = dayGroup(d.started);
      const g = out.find((x) => x.label === label);
      g ? g.items.push(d) : out.push({ label, items: [d] });
    }
    return { out, count: list.length };
  }, [items, filter, q]);

  return (
    <main className="pg dlpg">
      <div className="ct">
        <PageHead title="Downloads">
          <div className="bgroup">
            <button className="btn" onClick={() => void call("downloads_open_folder").catch(toast)}><Icon name="folder" /> Open folder</button>
            <button className="btn" disabled={!finished} title="The files stay where they are" onClick={() => void call("downloads_clear").catch(toast)}><Icon name="close" /> Clear list</button>
          </div>
        </PageHead>

        <label className="srch">
          <Icon name="search" />
          <input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Search downloads" aria-label="Search downloads" spellCheck={false} />
        </label>
        {kinds.size > 1 && (
          <Segmented fill label="Filter by type" value={filter} onChange={setFilter} options={FILTERS.filter((f) => f.id === "all" || f.id === filter || kinds.has(f.id)).map((f) => ({ value: f.id, label: f.label }))} />
        )}

        {groups.count === 0 ? (
          <div className="card">
            <div className="empty">
              <div className="glyph"><Icon name="download" /></div>
              <b>{items.length === 0 ? "No downloads yet" : "Nothing matches"}</b>
              {items.length === 0 ? "Files you download will appear here." : "Try a different search or filter."}
            </div>
          </div>
        ) : (
          groups.out.map((g) => (
            <section key={g.label} aria-label={g.label}>
              <div className="sec2">{g.label}</div>
              <div className="card">
                {g.items.map((d) => (
                  <DownloadRow
                    key={d.id}
                    d={d}
                    onReveal={() => void call("download_reveal", { id: d.id }).catch(toast)}
                    onRetry={() => retryDownload(d.url)}
                    onOpen={() => call("download_open", { id: d.id }).catch(toast)}
                    more={
                      <>
                        <button
                          className="ib"
                          title="More options"
                          aria-label="More options"
                          aria-haspopup="menu"
                          aria-expanded={menu === d.id}
                          onPointerDown={(e) => e.stopPropagation()}
                          onClick={() => setMenu(menu === d.id ? null : d.id)}
                        >
                          <Icon name="dotsH" />
                        </button>
                        {menu === d.id && (
                          <div className="menu-pop" onPointerDown={(e) => e.stopPropagation()}>
                            <Menu label={d.name} onClose={() => setMenu(null)}>
                              {d.state === "done" && !d.missing && (
                                <>
                                  <MenuItem icon="file" onClick={() => { setMenu(null); void call("download_open", { id: d.id }).catch(toast); }}>Open</MenuItem>
                                  <MenuItem icon="folder" onClick={() => { setMenu(null); void call("download_reveal", { id: d.id }).catch(toast); }}>Show in folder</MenuItem>
                                </>
                              )}
                              <MenuItem icon="link" onClick={() => { setMenu(null); void copyText(d.url, "Link copied"); }}>Copy download link</MenuItem>
                              {/* one that is running is cancelled first: out of the list, nothing could stop it */}
                              {d.state !== "progress" && (
                                <>
                                  <hr />
                                  <MenuItem icon="close" onClick={() => { setMenu(null); void call("download_remove", { id: d.id, deleteFile: false }).catch(toast); }}>Remove from list</MenuItem>
                                </>
                              )}
                              {d.state === "done" && !d.missing && (
                                <MenuItem icon="trash" danger onClick={() => { if (armed !== d.id) return setArmed(d.id); setMenu(null); void call("download_remove", { id: d.id, deleteFile: true }).catch(toast); }}>{armed === d.id ? "Press again to delete" : "Delete file"}</MenuItem>
                              )}
                            </Menu>
                          </div>
                        )}
                      </>
                    }
                  />
                ))}
              </div>
            </section>
          ))
        )}
      </div>
    </main>
  );
}
