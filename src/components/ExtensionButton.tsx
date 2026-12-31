import { useEffect, useRef } from "react";
import { toast } from "../features/panes/toast";
import { storeExtension } from "../lib/store-page";
import { changeExtension, loadExtensions, useExtensions } from "../state/extensions";
import { openOverlay, useOverlay } from "../state/overlay";
import { inSessions, useApp } from "../state/store";
import { Icon } from "./Icon";

/** The running extensions that have something to open. Not there at all until you have one. */
export function ExtensionButton() {
  const items = useExtensions((s) => s.info?.items);
  const open = useOverlay((s) => s.open === "extensions");
  const ref = useRef<HTMLButtonElement>(null);
  useEffect(() => void loadExtensions(), []);
  const usable = items?.filter((x) => x.running && x.popup) ?? [];
  if (!usable.length) return null;
  return (
    <button
      ref={ref}
      className="ib ext-btn"
      title="Extensions"
      aria-label="Extensions"
      aria-haspopup="menu"
      aria-expanded={open}
      style={open ? { background: "var(--s3)", color: "var(--tx)" } : undefined}
      onClick={() => void openOverlay("extensions", ref.current!, { rows: usable.length + 1, seps: 1, data: usable.map(({ name, title, icon }) => ({ name, title, icon })) })}
    >
      <Icon name="puzzle" />
    </button>
  );
}

/** The store's own "Add to Chrome" button only works in Chrome, so its pages get ours in the toolbar. */
export function AddExtension() {
  const id = useApp((s) => {
    const t = s.tabs.find((x) => x.id === s.activeId);
    return t?.kind === "web" && !inSessions(s) ? storeExtension(t.url) : null;
  });
  const known = useExtensions((s) => !!s.info?.items.some((x) => x.name === id));
  const busy = useExtensions((s) => s.busy);
  if (!id) return null;
  const manage = () => useApp.getState().openInternal("extensions");
  return (
    <button
      className={`btn add-ext${known ? "" : " pri"}`}
      disabled={busy}
      onClick={() => (known ? manage() : void changeExtension("extension_add", { from: id }).then(manage).catch(toast))}
    >
      {busy ? "Adding…" : known ? "Manage extension" : "Add to Threadix"}
    </button>
  );
}
