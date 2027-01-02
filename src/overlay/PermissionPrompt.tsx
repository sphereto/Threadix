import { useEffect } from "react";
import { call, on } from "../lib/tauri";
import { question, usePermissionRequests } from "../state/permissions";

const BAR = { display: "flex", gap: 8, alignItems: "center", justifyContent: "center", flexWrap: "wrap", padding: "8px 12px", fontSize: 13, color: "var(--tx)", borderBottom: "1px solid currentColor" } as const;

/** The question a site raises about a permission (T8). It sits above the page, in the interface's
 *  own area, because a page painted by the engine would cover anything placed over it. */
export function PermissionPrompt() {
  const first = usePermissionRequests((s) => s.queue[0]);
  const more = usePermissionRequests((s) => Math.max(0, s.queue.length - 1));

  useEffect(() => {
    const { add, remove, clear } = usePermissionRequests.getState();
    const stops = [
      on<{ id: number; label: string; origin: string; kind: string }>("permission://request", add),
      on<{ id: number }>("permission://closed", ({ id }) => remove(id)),
      on("security://locked", clear),
    ];
    return () => stops.forEach((s) => void s.then((off) => off()));
  }, []);

  if (!first) return null;
  const answer = (decision: "allow" | "deny", remember: boolean) => {
    usePermissionRequests.getState().remove(first.id);
    void call("permission_respond", { id: first.id, decision, remember }).catch(() => {});
  };
  return (
    <div role="alertdialog" aria-label="Permission request" style={BAR}>
      <span><b>{question(first)}</b>{more > 0 && <small> ({more} more waiting)</small>}</span>
      <button className="btn" onClick={() => answer("allow", true)}>Allow</button>
      <button className="btn" onClick={() => answer("allow", false)}>Only this time</button>
      <button className="btn" onClick={() => answer("deny", false)}>Not now</button>
      <button className="btn" onClick={() => answer("deny", true)}>Block</button>
    </div>
  );
}
