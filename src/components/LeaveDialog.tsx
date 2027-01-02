import { useLeave } from "../state/leave";

export function LeaveDialog() {
  const asking = useLeave((s) => s.asking);
  if (!asking) return null;
  const title = asking.quit ? "Close Threadix?" : "Leave this page?";
  return (
    <div className="leave" role="alertdialog" aria-modal="true" aria-label={title} onKeyDown={(e) => e.key === "Escape" && asking.answer(false)}>
      <div>
        <b>{title}</b>
        <p>Changes you made on “{asking.title}”{asking.others ? ` and ${asking.others} more page${asking.others === 1 ? "" : "s"}` : ""} may not be saved.</p>
        <div className="leave-btns">
          {/* staying is the safe answer, so Enter gives it */}
          <button className="btn" autoFocus onClick={() => asking.answer(false)}>
            Stay
          </button>
          <button className="btn" onClick={() => asking.answer(true)}>
            {asking.quit ? "Close" : "Leave"}
          </button>
        </div>
      </div>
    </div>
  );
}
