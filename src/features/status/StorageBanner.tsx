import { useProblems } from "./problems";

const BAR = { padding: "6px 12px", fontSize: 12, textAlign: "center", color: "var(--tx)", borderBottom: "1px solid currentColor" } as const;

export function StorageBanner() {
  const failed = useProblems((s) => s.saveFailed);
  const missing = useProblems((s) => s.driveMissing);
  const lost = useProblems((s) => s.lostOnLock);
  return (
    <>
      {(failed || missing) && (
        <div role="alert" style={BAR}>
          {missing
            ? "The drive with your Threadix data is gone. Reconnect it before locking or closing, or recent changes will be lost."
            : "Your latest changes could not be saved. Check that the disk is connected, writable and not full. Locking or closing before it saves will lose them."}
        </div>
      )}
      {lost && (
        <div role="alert" style={BAR}>
          Some changes could not be saved before Threadix locked, so they were lost.{" "}
          <button className="btn" onClick={() => useProblems.setState({ lostOnLock: false })}>OK</button>
        </div>
      )}
    </>
  );
}
