import { useState } from "react";
import { PROVIDERS } from "../../lib/providers";
import { addSession, editSession } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useApp } from "../../state/store";
import { messageOf } from "./toast";
import { checkSessionAddress, sameSite } from "./model";
import type { Isolated } from "../../lib/ws-types";

/** Colours offered for a chip; the first is "none" (the site's own colour or a neutral one). */
export const CHIP_COLORS = ["#d4a27f", "#7fd1b0", "#9aa8ff", "#6fc3d6", "#f0a45c", "#e6a1c0", "#e0cf8a", "#c9c9d1"] as const;

/** Add a session, or edit one. Pre-checks the address; shows the backend's refusal inline. */
export function SessionEditor({ session, onDone }: { session?: Isolated; onDone(): void }) {
  const engine = useSettings((s) => s.searchEngine);
  const all = useApp((s) => s.ws.isolated);
  const activeProfile = useApp((s) => s.ws.activeProfile);
  const have = all.filter((s) => s.profileId === activeProfile);
  const [name, setName] = useState(session?.name ?? "");
  const [address, setAddress] = useState(session?.url ?? "");
  const [color, setColor] = useState<string | null>(session?.color ?? null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  const suggestions = session ? [] : PROVIDERS.filter((p) => !have.some((s) => sameSite(s.url, p.url)));

  const submit = async () => {
    const check = checkSessionAddress(address, engine);
    if (!check.ok) return setError(check.reason);
    setBusy(true);
    setError("");
    try {
      if (session) {
        const edit: { name?: string; url?: string; color?: string | null } = { color };
        if (name.trim() && name.trim() !== session.name) edit.name = name.trim();
        if (check.url !== session.url) edit.url = address;
        await editSession(session.id, edit);
      } else {
        await addSession({ name: name.trim(), input: address, color });
      }
      onDone();
    } catch (e) {
      setError(messageOf(e));
      setBusy(false);
    }
  };

  const quick = async (p: (typeof PROVIDERS)[number]) => {
    setBusy(true);
    try {
      await addSession({ name: p.name, input: p.url, color: p.color });
      onDone();
    } catch (e) {
      setError(messageOf(e));
      setBusy(false);
    }
  };

  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "Enter" && (e.target as HTMLElement).tagName === "INPUT") {
      e.preventDefault();
      void submit();
    }
  };

  return (
    <div className="ed" onKeyDown={onKey}>
      <div className="ed-h">{session ? "Edit session" : "Add a session"}</div>
      <p className="ed-note">A session keeps its own logins, separate from your tabs.</p>
      {suggestions.length > 0 && (
        <div className="ed-quick" role="group" aria-label="Popular sites">
          {suggestions.map((p) => (
            <button key={p.id} className="prov" disabled={busy} onClick={() => void quick(p)}>
              <i className="fv" style={{ background: p.color }} />
              {p.name}
            </button>
          ))}
        </div>
      )}
      <label className="ed-l">
        Address
        <input className="field wide" value={address} spellCheck={false} placeholder="claude.ai" aria-label="Address" onChange={(e) => setAddress(e.target.value)} />
      </label>
      <label className="ed-l">
        Name
        <input className="field wide" value={name} placeholder="Defaults to the site name" aria-label="Name" maxLength={40} onChange={(e) => setName(e.target.value)} />
      </label>
      <div className="ed-l" role="radiogroup" aria-label="Colour">
        Colour
        <div className="sw">
          <button role="radio" aria-checked={color === null} aria-label="No colour" title="No colour" className={color === null ? "on none" : "none"} onClick={() => setColor(null)} />
          {CHIP_COLORS.map((c) => (
            <button key={c} role="radio" aria-checked={color === c} aria-label={c} className={color === c ? "on" : ""} style={{ background: c }} onClick={() => setColor(c)} />
          ))}
        </div>
      </div>
      {error && (
        <div className="ed-err" role="alert">
          {error}
        </div>
      )}
      <div className="ed-f">
        <button className="lk" onClick={onDone}>
          Cancel
        </button>
        <button className="lk a" disabled={busy} onClick={() => void submit()}>
          {session ? "Save" : "Add"}
        </button>
      </div>
    </div>
  );
}
