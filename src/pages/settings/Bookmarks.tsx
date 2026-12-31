import { useState } from "react";
import { Row } from "../../components/Controls";
import { Flow } from "../../features/flow/Flow";
import { exportBookmarks, parseBookmarks } from "../../lib/bookmarks";
import { uid } from "../../lib/format";
import { hasWords } from "../../lib/omnibox";
import { useApp } from "../../state/store";
import type { Bookmark } from "../../types";

/** Rows drawn at once: an import can bring thousands. */
const STEP = 100;

export default function Bookmarks() {
  const items = useApp((s) => s.bookmarks);
  const [msg, setMsg] = useState("");
  const [q, setQ] = useState("");
  const [limit, setLimit] = useState(STEP);
  const words = q.toLowerCase().split(/\s+/).filter(Boolean);
  const shown = items.filter((b) => hasWords(`${b.title} ${b.url} ${b.folder ?? ""}`, words));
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
      {folders.map((f) => <FolderRow key={f} name={f} count={items.filter((b) => b.folder === f).length} />)}
      {items.length > 8 && (
        <Row title="Your bookmarks" hint={`${shown.length.toLocaleString()} of ${items.length.toLocaleString()}`}>
          <input className="field" placeholder="Find a bookmark" aria-label="Find a bookmark" value={q} spellCheck={false} onChange={(e) => setQ(e.target.value)} />
        </Row>
      )}
      {shown.slice(0, limit).map((b) => <BookmarkRow key={b.id} b={b} />)}
      {shown.length > limit && (
        <Row title={`${(shown.length - limit).toLocaleString()} more`} hint="Or find one by name above">
          <button className="btn" onClick={() => setLimit(limit + STEP)}>Show more</button>
        </Row>
      )}
    </>
  );
}

/** A folder: rename it, open everything in it, or remove it. */
function FolderRow({ name, count }: { name: string; count: number }) {
  const [to, setTo] = useState(name);
  const s = useApp.getState();
  const save = () => (to.trim() ? s.renameFolder(name, to) : setTo(name));
  return (
    <Row title={name} hint={`Folder · ${count} bookmark${count === 1 ? "" : "s"}`}>
      <span className="bk-ctl">
        <input className="field" aria-label={`Name of folder ${name}`} value={to} maxLength={100} onChange={(e) => setTo(e.target.value)} onBlur={save} onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()} />
        <span className="bgroup">
          <button className="btn" onClick={() => void s.openFolder(name)}>Open all</button>
          <button className="btn" aria-label={`Remove folder ${name}`} onClick={() => s.removeFolder(name)}>Remove</button>
        </span>
      </span>
    </Row>
  );
}

function BookmarkRow({ b }: { b: Bookmark }) {
  const [edit, setEdit] = useState<{ title: string; url: string; folder: string } | null>(null);
  const [error, setError] = useState("");
  const s = useApp.getState();
  if (!edit) {
    return (
      <Row title={b.title} hint={b.folder ? `${b.folder} · ${b.url}` : b.url}>
        <span className="bgroup">
          <button className="btn" aria-label={`Edit ${b.title}`} onClick={() => (setError(""), setEdit({ title: b.title, url: b.url, folder: b.folder ?? "" }))}>Edit</button>
          <button className="btn" aria-label={`Remove ${b.title}`} onClick={() => s.removeBookmark(b.id)}>Remove</button>
        </span>
      </Row>
    );
  }
  return (
    <form
      className="bk-edit"
      aria-label={`Edit ${b.title}`}
      onKeyDown={(e) => e.key === "Escape" && setEdit(null)}
      onSubmit={(e) => {
        e.preventDefault();
        // an address left alone is kept exactly as it was
        const change = edit.url === b.url ? { title: edit.title, folder: edit.folder } : edit;
        if (s.editBookmark(b.id, change)) setEdit(null);
        else setError("Enter a web address, such as example.com.");
      }}
    >
      <input className="field" autoFocus aria-label="Name" placeholder="Name" value={edit.title} onChange={(e) => setEdit({ ...edit, title: e.target.value })} />
      <input className="field" aria-label="Address" placeholder="Address" value={edit.url} aria-invalid={!!error} spellCheck={false} onChange={(e) => (setError(""), setEdit({ ...edit, url: e.target.value }))} />
      <input className="field" aria-label="Folder" placeholder="Folder" list="bm-folders" value={edit.folder} onChange={(e) => setEdit({ ...edit, folder: e.target.value })} />
      <span className="bgroup">
        <button className="btn pri" type="submit">Save</button>
        <button className="btn" type="button" onClick={() => setEdit(null)}>Cancel</button>
      </span>
      {error && <p role="alert">{error}</p>}
    </form>
  );
}
