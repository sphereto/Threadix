import { useLeave } from "../state/leave";

export function LeaveDialog() {
  const asking = useLeave((s) => s.asking);
  if (!asking) return null;
  return (
    <div className="leave" role="alertdialog" aria-modal="true" aria-label="Leave this page?" onKeyDown={(e) => e.key === "Escape" && asking.answer(false)}>
      <div>
        <b>Leave this page?</b>
        <p>Changes you made on “{asking.title}” may not be saved.</p>
        <div className="leave-btns">
          {/* staying is the safe answer, so Enter gives it */}
          <button className="btn" autoFocus onClick={() => asking.answer(false)}>
            Stay
          </button>
          <button className="btn" onClick={() => asking.answer(true)}>
            Leave
          </button>
        </div>
      </div>
    </div>
  );
}
