import { useRef, useState } from "react";
import { Icon } from "../../components/Icon";
import { useApp } from "../../state/store";
import { runWs, tryWs } from "../../state/wsrun";
import { messageOf } from "./toast";
import { Popover } from "./Popover";
import { SessionEditor } from "./SessionEditor";

type View = "list" | "add" | "new" | "rename" | "delete";

/** The `v` before the chips: pick the profile (group of sessions) on the toolbar, and add to it. */
export function ProfileMenu() {
  const profiles = useApp((s) => s.ws.profiles);
  const active = useApp((s) => s.ws.profiles.find((p) => p.id === s.ws.activeProfile));
  const btn = useRef<HTMLButtonElement>(null);
  const [view, setView] = useState<View | null>(null);
  const [name, setName] = useState("");
  const [error, setError] = useState("");

  const close = () => {
    setView(null);
    requestAnimationFrame(() => btn.current?.focus());
  };
  const go = (v: View) => {
    setError("");
    setName(v === "rename" ? (active?.name ?? "") : "");
    setView(v);
  };
  const save = async () => {
    try {
      if (view === "rename") await runWs("profile_rename", { id: active?.id, name });
      else await runWs("profile_add", { name });
      close();
    } catch (e) {
      setError(messageOf(e));
    }
  };

  return (
    <>
      <button
        ref={btn}
        className="ib profile-btn"
        title={`Profile: ${active?.name ?? ""}`}
        aria-label="Profiles and sessions"
        aria-expanded={view !== null}
        onClick={() => go("list")}
      >
        <Icon name="chevron" />
      </button>

      {view && btn.current && (
        // keyed so each step focuses its own first control
        <Popover key={view} anchor={btn.current} label="Profiles and sessions" width={view === "add" ? 320 : 248} role={view === "list" ? "menu" : "dialog"} onClose={close}>
          {view === "list" && (
            <div className="mn">
              <div className="mn-h">Profiles</div>
              {profiles.map((p) => (
                <button
                  key={p.id}
                  className="mi"
                  role="menuitemradio"
                  aria-checked={p.id === active?.id}
                  onClick={() => (close(), void tryWs("profile_switch", { id: p.id }))}
                >
                  <Icon name={p.id === active?.id ? "check" : "folder"} /> <span>{p.name}</span>
                </button>
              ))}
              <hr />
              <button className="mi" role="menuitem" onClick={() => go("add")}>
                <Icon name="plus" /> <span>Add session…</span>
              </button>
              <button className="mi" role="menuitem" onClick={() => go("new")}>
                <Icon name="folder" /> <span>New profile…</span>
              </button>
              <button className="mi" role="menuitem" onClick={() => go("rename")}>
                <Icon name="gear" /> <span>Rename profile…</span>
              </button>
              <button className="mi" role="menuitem" disabled={profiles.length < 2} onClick={() => go("delete")}>
                <Icon name="trash" /> <span>Delete profile…</span>
              </button>
            </div>
          )}
          {view === "add" && <SessionEditor onDone={close} />}
          {(view === "new" || view === "rename") && (
            <div className="ed">
              <div className="ed-h">{view === "new" ? "New profile" : "Rename profile"}</div>
              <input
                className="field wide"
                aria-label="Profile name"
                placeholder={`Profile ${profiles.length + 1}`}
                value={name}
                maxLength={40}
                onChange={(e) => setName(e.target.value)}
                onKeyDown={(e) => e.key === "Enter" && (e.preventDefault(), void save())}
              />
              {error && (
                <p className="ed-note" role="alert">
                  {error}
                </p>
              )}
              <div className="ed-f">
                <button className="lk" onClick={close}>
                  Cancel
                </button>
                <button className="lk" onClick={() => void save()}>
                  Save
                </button>
              </div>
            </div>
          )}
          {view === "delete" && active && (
            <div className="ed">
              <div className="ed-h">Delete {active.name}?</div>
              <p className="ed-note">Its sessions are removed with it. Your tabs are not affected.</p>
              <div className="ed-f">
                <button className="lk" onClick={close}>
                  Cancel
                </button>
                <button className="lk danger" onClick={() => (close(), void tryWs("profile_remove", { id: active.id }))}>
                  Delete
                </button>
              </div>
            </div>
          )}
        </Popover>
      )}
    </>
  );
}
