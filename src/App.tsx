import { useEffect, useState } from "preact/hooks";
import { api, type SecurityStatus } from "./lib/api";
import { LockScreen } from "./features/lock/LockScreen";
import { Workspace } from "./features/workspace/Workspace";

export function App() {
  const [status, setStatus] = useState<SecurityStatus | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const refresh = () => api.securityStatus().then(setStatus);
  useEffect(() => void refresh(), []);

  if (!status) return null;
  if (!status.unlocked) {
    return (
      <LockScreen
        status={status}
        notice={notice}
        onDone={(warning) => {
          setNotice(warning);
          void refresh();
        }}
      />
    );
  }
  return (
    <Workspace
      notice={notice}
      onLocked={(warning) => {
        setNotice(warning);
        void refresh();
      }}
    />
  );
}
