import { useEffect, useMemo, useState } from "react";
import { toast } from "../features/panes/toast";
import { call } from "../lib/tauri";
import { dayGroup, fileCategory, type FileCategory } from "../lib/format";
import { DownloadRow } from "../components/DownloadRow";
import { Icon } from "../components/Icon";
import { retryDownload } from "../state/commands";
import { useDownloads } from "../state/downloads";
import type { Download } from "../types";

const FILTERS: { id: "all" | FileCategory; label: string }[] = [
  { id: "all", label: "All" },
  { id: "documents", label: "Documents" },
  { id: "images", label: "Images" },
  { id: "archives", label: "Archives" },
];

export function DownloadsPage() {
  const items = useDownloads((s) => s.items);
  const [filter, setFilter] = useState<"all" | FileCategory>("all");
  const [q, setQ] = useState("");
  const [menu, setMenu] = useState<string | null>(null);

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
        <div className="head">
          <h1 className="h1">Downloads</h1>
          <div className="fc" role="group" aria-label="Filter by type">
            {FILTERS.map((f) => (
              <button key={f.id} className={filter === f.id ? "on" : ""} aria-pressed={filter === f.id} onClick={() => setFilter(f.id)}>
                {f.label}
              </button>
            ))}
          </div>
        </div>

        <label className="srch">
          <Icon name="search" />
          <input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Search downloads" aria-label="Search downloads" />
        </label>

        {groups.count === 0 ? (
          <div className="card">
            <div className="empty">
              <div className="glyph"><Icon name="download" /></div>
              <b>{items.length === 0 ? "No downloads yet" : "Nothing matches"}</b>
              {items.length === 0 ? "Files you download will appear here." : "Try a different search or filter."}
            </div>
          </div>
        ) : (
          groups.out.map((g, gi) => (
            <div key={g.label}>
              <div className="sec2" style={gi === 0 ? { marginTop: 20 } : undefined}>{g.label}</div>
              <div className="card">
                {g.items.map((d) => (
                  <DownloadRow
                    key={d.id}
                    d={d}
                    onReveal={() => call("download_reveal", { id: d.id })}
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
                          <div className="menu-pop" role="menu" onPointerDown={(e) => e.stopPropagation()}>
                            {d.state === "done" && (
                              <>
                                <button role="menuitem" onClick={() => { setMenu(null); void call("download_open", { id: d.id }).catch(toast); }}><Icon name="file" /> Open</button>
                                <button role="menuitem" onClick={() => { setMenu(null); void call("download_reveal", { id: d.id }); }}><Icon name="folder" /> Show in folder</button>
                              </>
                            )}
                            <button role="menuitem" onClick={() => { setMenu(null); void navigator.clipboard?.writeText(d.url); }}><Icon name="link" /> Copy download link</button>
                            <hr />
                            <button role="menuitem" onClick={() => { setMenu(null); void call("download_remove", { id: d.id, deleteFile: false }); }}><Icon name="close" /> Remove from list</button>
                            {d.state === "done" && (
                              <button role="menuitem" className="danger" onClick={() => { setMenu(null); void call("download_remove", { id: d.id, deleteFile: true }); }}><Icon name="trash" /> Delete file</button>
                            )}
                          </div>
                        )}
                      </>
                    }
                  />
                ))}
              </div>
            </div>
          ))
        )}
      </div>
    </main>
  );
}
