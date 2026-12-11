import { dismissToast, useToast } from "./toast";

/** Shows the latest refusal (too many tabs, too many panes) under the toolbar. */
export function Toast() {
  const message = useToast((s) => s.message);
  if (!message) return null;
  return (
    <div className="toast" role="status" aria-live="polite" onClick={dismissToast}>
      {message}
    </div>
  );
}
