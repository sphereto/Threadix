import { useState } from "react";
import { Row } from "../../components/Controls";
import { parseBookmarks } from "../../lib/bookmarks";
import { uid } from "../../lib/format";
import { useApp } from "../../state/store";

export default function Bookmarks() {
  const items = useApp((s) => s.bookmarks);
  const [msg, setMsg] = useState("");
  const folders = [...new Set(items.flatMap((b) => (b.folder ? [b.folder] : [])))];

  const load = async (file: File | undefined) => {
    if (!file) return;
    const seen = new Set(useApp.getState().bookmarks.map((b) => b.url));
    const added = parseBookmarks(await file.text())
      .filter((b) => !seen.has(b.url) && seen.add(b.url))
      .map((b) => ({ ...b, id: uid(6) }));
    useApp.setState((s) => ({ bookmarks: [...s.bookmarks, ...added] }));
    setMsg(`Added ${added.length} bookmarks.`);
  };

  return (
    <>
      <Row title="Import bookmarks" hint={msg || "An HTML file exported from Chrome, Edge or Firefox"}>
        <label className="btn">
          Choose file
          <input type="file" hidden accept=".html,.htm" aria-label="Import bookmarks" onChange={(e) => (void load(e.target.files?.[0]), (e.target.value = ""))} />
        </label>
      </Row>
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
