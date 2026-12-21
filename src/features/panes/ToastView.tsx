import { AnimatePresence, m } from "motion/react";
import { enter, leave } from "../../lib/motion";
import { dismissToast, useToast } from "./toast";

/**
 * Shows the latest refusal (too many tabs, too many panes). It sits over the address bar, not under the toolbar:
 * native page views paint above anything in the page area, so a message down there is never seen while a page shows.
 */
export function Toast() {
  const message = useToast((s) => s.message);
  const undo = useToast((s) => s.undo);
  return (
    <AnimatePresence>
      {message && (
        <m.div
          key={message}
          className="toast"
          role="status"
          aria-live="polite"
          onClick={dismissToast}
          style={{ x: "-50%" }}
          initial={{ opacity: 0, y: "-72%", scale: 0.97 }}
          animate={{ opacity: 1, y: "-50%", scale: 1, transition: enter }}
          exit={{ opacity: 0, y: "-60%", transition: leave }}
        >
          {message}
          {undo && (
            <button type="button" className="toast-undo" onClick={() => undo()}>Undo</button>
          )}
        </m.div>
      )}
    </AnimatePresence>
  );
}
