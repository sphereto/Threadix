import { useProblems } from "./problems";

export function StorageBanner() {
  const failed = useProblems((s) => s.saveFailed);
  const missing = useProblems((s) => s.driveMissing);
  if (!failed && !missing) return null;
  return (
    <div role="alert" style={{ padding: "6px 12px", fontSize: 12, textAlign: "center", color: "var(--tx)", borderBottom: "1px solid currentColor" }}>
      {missing
        ? "The drive with your Threadix data is gone. Reconnect it before closing, or recent changes will be lost."
        : "Your latest changes could not be saved. Check that the disk is connected, writable and not full."}
    </div>
  );
}
