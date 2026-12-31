import { useEffect, useRef, useState } from "react";
import { create } from "zustand";
import { Icon } from "../../components/Icon";
import { call } from "../../lib/tauri";
import { openOverlay, useOverlay } from "../../state/overlay";
import { useApp } from "../../state/store";
import { runWs, tryWs } from "../../state/wsrun";
import { messageOf } from "./toast";
import { Popover } from "./Popover";
import { SessionEditor } from "./SessionEditor";

export type ProfileView = "add" | "new" | "rename" | "delete";

/** The step picked in the menu. The menu itself is a popout; the steps with a form are drawn here. */
export const useProfileView = create<{ view: ProfileView | null }>(() => ({ view: null }));
const setView = (view: ProfileView | null) => useProfileView.setState({ view });

/** The `v` before the chips: pick the profile (group of sessions) on the toolbar, and add to it. */
export function ProfileMenu() {
  const profiles = useApp((s) => s.ws.profiles);
  const active = useApp((s) => s.ws.profiles.find((p) => p.id === s.ws.activeProfile));
  const btn = useRef<HTMLButtonElement>(null);
  const view = useProfileView((s) => s.view);
  const open = useOverlay((s) => s.open === "profiles");
  const [name, setName] = useState("");
  const [error, setError] = useState("");

  const close = () => {
    setView(null);
    requestAnimationFrame(() => btn.current?.focus());
  };
  useEffect(() => {
    if (!view) return;
    setError("");
    setName(view === "rename" ? (useApp.getState().ws.profiles.find((p) => p.id === useApp.getState().ws.activeProfile)?.name ?? "") : "");
    void call("ui_focus").catch(() => {}); // the popout had the keyboard
  }, [view]);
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
        aria-expanded={open || view !== null}
        onClick={() => void openOverlay("profiles", btn.current!, { rows: profiles.length + 5, seps: 1, data: { profiles: profiles.map(({ id, name }) => ({ id, name })), active: active?.id } })}
      >
        <Icon name="chevron" />
      </button>

      {view && btn.current && (
        // keyed so each step focuses its own first control
        <Popover key={view} anchor={btn.current} label="Profiles and sessions" width={view === "add" ? 320 : 248} onClose={close}>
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
