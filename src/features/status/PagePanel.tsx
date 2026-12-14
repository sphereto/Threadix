import { call } from "../../lib/tauri";
import { toast } from "../panes/toast";
import { useProblems, type PageProblem } from "./problems";

const TEXT: Record<PageProblem, string> = {
  crashed: "This page crashed twice.",
  stuck: "This page stopped responding.",
};

/** Shown where the page would be; the native view is hidden while it is up. */
export function PagePanel({ label }: { label: string }) {
  const problem = useProblems((s) => s.pages[label]);
  const setPage = useProblems((s) => s.setPage);
  if (!problem) return null;
  const retry = () =>
    call("view_retry", { label })
      .then(() => setPage(label, null))
      .catch(toast);
  return (
    <div role="alert" style={{ position: "absolute", inset: 0, display: "grid", placeContent: "center", justifyItems: "center", gap: 12, padding: 16, textAlign: "center" }}>
      <p>{TEXT[problem]}</p>
      <div style={{ display: "flex", gap: 8 }}>
        <button className="btn" onClick={retry}>Try again</button>
        {problem === "stuck" && <button className="btn" onClick={() => setPage(label, null)}>Keep waiting</button>}
      </div>
    </div>
  );
}
