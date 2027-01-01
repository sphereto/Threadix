import { useEffect, useState } from "react";
import { Icon } from "../components/Icon";
import { PageHead } from "../components/List";
import { Toggle } from "../components/Controls";
import { messageOf } from "../features/panes/toast";
import { describeAccess } from "../lib/store-page";
import { call } from "../lib/tauri";
import { changeExtension, loadExtensions, useExtensions, type Extension } from "../state/extensions";
import { tabLabel } from "../state/native";
import { inSessions, useApp } from "../state/store";

const STORE = "https://chromewebstore.google.com/category/extensions";

function status(x: Extension): string {
  if (x.running && !x.on) return "Turns off when you restart Threadix";
  if (!x.running && x.on) return "Starts when you restart Threadix";
  if (x.running && x.waiting) return "Updates when you restart Threadix";
  return x.on ? "On" : "Off";
}

export function ExtensionsPage() {
  const { info, busy } = useExtensions();
  const [from, setFrom] = useState("");
  const [error, setError] = useState("");
  const [armed, setArmed] = useState<string | null>(null);
  useEffect(() => void loadExtensions(), []);

  const run = async (...args: Parameters<typeof changeExtension>) => {
    setError("");
    try {
      await changeExtension(...args);
      return true;
    } catch (e) {
      setError(messageOf(e));
      return false;
    }
  };
  const add = async (e: React.FormEvent) => {
    e.preventDefault();
    if (from.trim() && (await run("extension_add", { from }))) setFrom("");
  };
  const items = info?.items ?? [];

  return (
    <main className="pg dlpg expg">
      <div className="ct">
        <PageHead title="Extensions">
          <div className="bgroup">
            <button className="btn" onClick={() => void call("extensions_open_folder").catch((e) => setError(messageOf(e)))}><Icon name="folder" /> Open folder</button>
            <button className="btn" onClick={() => useApp.getState().openUrl(STORE, { newTab: true })}><Icon name="external" /> Chrome Web Store</button>
          </div>
        </PageHead>

        <form className="ex-add" onSubmit={add}>
          <label className="srch">
            <Icon name="puzzle" />
            <input value={from} onChange={(e) => setFrom(e.target.value)} placeholder="Paste an extension’s address from the store" aria-label="Address of an extension in the store" spellCheck={false} />
          </label>
          <button className="btn pri" type="submit" disabled={busy || !from.trim()}>{busy ? "Working…" : "Add"}</button>
        </form>
        {error && <p className="ex-note bad" role="alert">{error}</p>}
        {info?.waiting && <p className="ex-note" role="status">Close Threadix and open it again to finish. Your tabs come back if Settings is set to restore them.</p>}
        {info?.stray && <p className="ex-note bad" role="alert">No extension can run: “{info.stray}” in the extensions folder is not an extension. Remove it, then restart.</p>}

        <div className="card">
          {!items.length ? (
            <div className="empty">
              <div className="glyph"><Icon name="puzzle" /></div>
              <b>No extensions yet</b>
              Open one in the Chrome Web Store and choose “Add to Threadix” in the toolbar.
            </div>
          ) : (
            items.map((x) => {
              const access = describeAccess(x.permissions, x.sites);
              return (
                <div className="ex" key={x.name}>
                  <span className="ex-i">{x.icon ? <img src={x.icon} alt="" /> : <Icon name="puzzle" />}</span>
                  <div className="ex-t">
                    <b>{x.title} <small>{x.version}</small></b>
                    {x.description && <p>{x.description}</p>}
                    {access.length > 0 && (
                      <ul aria-label={`What ${x.title} can do`}>
                        {access.map((a) => <li key={a}>{a}</li>)}
                      </ul>
                    )}
                    <div className="ex-f">
                      <span>{status(x)}</span>
                      {x.options && <button className="lk" onClick={(e) => void openExtension(x.name, true, e.currentTarget).catch((er) => setError(messageOf(er)))}>Its settings</button>}
                      {x.fromStore && <button className="lk" disabled={busy} onClick={() => void run("extension_add", { from: x.name })}>Get the latest version</button>}
                      <button
                        className="lk danger"
                        disabled={busy}
                        onBlur={() => setArmed(null)}
                        onClick={() => {
                          if (armed === x.name) void run("extension_remove", { name: x.name });
                          setArmed(armed === x.name ? null : x.name);
                        }}
                      >
                        {armed === x.name ? "Press again to remove" : "Remove"}
                      </button>
                    </div>
                  </div>
                  <Toggle label={`${x.title} on`} on={x.on} onChange={(on) => void run("extension_set", { name: x.name, on })} />
                </div>
              );
            })
          )}
        </div>
        <p className="ex-note">
          Only add extensions you trust: one that can read every site can read Threadix’s own screens too. They don’t update by themselves, and a few won’t work outside Chrome.
        </p>
      </div>
    </main>
  );
}

export function openExtension(name: string, options: boolean, anchor: HTMLElement) {
  const r = anchor.getBoundingClientRect();
  const s = useApp.getState();
  const page = s.activeTab();
  // the page it may act on: none on a screen of ours or beside AI panes. A private one is left out by the other side.
  const tab = page.kind === "web" && !inSessions(s) ? tabLabel(page.id) : null;
  return call("extension_open", { name, options, right: Math.round(r.right), top: Math.round(r.bottom + 6), tab });
}
