import { useState } from "react";
import { Row } from "../../components/Controls";
import { Flow } from "../../features/flow/Flow";
import { exportBookmarks, parseBookmarks } from "../../lib/bookmarks";
import { uid } from "../../lib/format";
import { useApp } from "../../state/store";

export default function Bookmarks() {
  const items = useApp((s) => s.bookmarks);
  const [msg, setMsg] = useState("");
  const folders = [...new Set(items.flatMap((b) => (b.folder ? [b.folder] : [])))];

  /** null: closed. An empty list: waiting for a file. */
  const [found, setFound] = useState<ReturnType<typeof parseBookmarks> | null>(null);

  const load = async (file: File | undefined) => {
    if (!file) return;
    const seen = new Set(useApp.getState().bookmarks.map((b) => b.url));
    const fresh = parseBookmarks(await file.text()).filter((b) => !seen.has(b.url) && seen.add(b.url));
    setFound(fresh);
    setMsg(fresh.length ? "" : "No new bookmarks in that file.");
  };
  const save = () => {
    const link = document.createElement("a");
    link.href = URL.createObjectURL(new Blob([exportBookmarks(useApp.getState().bookmarks)], { type: "text/html" }));
    link.download = "threadix-bookmarks.html";
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
  };
  const add = () => {
    const added = (found ?? []).map((b) => ({ ...b, id: uid(6) }));
    useApp.setState((s) => ({ bookmarks: [...s.bookmarks, ...added] }));
    setMsg(`Added ${added.length} bookmarks.`);
    setFound(null);
  };

  return (
    <>
      <Row title="Import bookmarks" hint={msg || "An HTML file exported from Chrome, Edge or Firefox"}>
        <button className="btn" onClick={() => (setFound([]), setMsg(""))}>Import…</button>
      </Row>
      <Row title="Export bookmarks" hint="Saves an HTML file to Downloads that any browser can import">
        <button className="btn" disabled={!items.length} onClick={save}>Export</button>
      </Row>
      {found && (
        <Flow
          title={found.length ? `${found.length} new bookmarks` : "Import bookmarks"}
          sub={found.length ? "Your existing bookmarks stay as they are." : msg || "Choose an HTML file exported from Chrome, Edge or Firefox."}
          step={found.length ? 1 : 0}
          action="Import"
          ready={found.length > 0}
          dirty={found.length > 0}
          onNext={add}
          onBack={found.length ? () => setFound([]) : undefined}
          onClose={() => setFound(null)}
        >
          {!found.length && (
            <label className="btn">
              Choose file
              <input type="file" hidden accept=".html,.htm" aria-label="Import bookmarks" onChange={(e) => (void load(e.target.files?.[0]), (e.target.value = ""))} />
            </label>
          )}
        </Flow>
      )}
      <datalist id="bm-folders">
        {folders.map((f) => (
          <option key={f} value={f} />
        ))}
      </datalist>
      {items.map((b) => (
        <Row key={b.id} title={b.title} hint={b.url}>
          <span className="bk-ctl">
          <input
            className="field"
            list="bm-folders"
            placeholder="Folder"
            aria-label={`Folder for ${b.title}`}
            value={b.folder ?? ""}
            onChange={(e) => useApp.setState((s) => ({ bookmarks: s.bookmarks.map((x) => (x.id === b.id ? { ...x, folder: e.target.value || undefined } : x)) }))}
          />
          <button className="btn" aria-label={`Remove ${b.title}`} onClick={() => useApp.getState().removeBookmark(b.id)}>
            Remove
          </button>
          </span>
        </Row>
      ))}
    </>
  );
}
