import { useEffect, useState } from "react";
import { Row, Segmented, Toggle } from "../../components/Controls";
import { call } from "../../lib/tauri";
import { patchSettings, useSettings } from "../../state/settings";

interface Status {
  dir: string;
  files: number;
  bytes: number;
}

/** Background monitoring: what it records, where, and how to turn it off. */
export function Monitoring() {
  const s = useSettings();
  const [status, setStatus] = useState<Status | null>(null);
  const [cap, setCap] = useState(String(s.monitorCapMb));
  const refresh = () => void call<Status | null>("monitor_status").then((v) => setStatus(v ?? null));
  useEffect(refresh, []);
  const mb = status ? (status.bytes / 1_048_576).toFixed(1) : "0";
  const saveCap = () => {
    const n = Math.min(1000, Math.max(5, Math.floor(Number(cap))));
    if (!Number.isFinite(n)) return setCap(String(s.monitorCapMb));
    setCap(String(n));
    patchSettings({ monitorCapMb: n });
  };
  return (
    <>
      <Row title="Background monitoring" hint="Writes errors, warnings, failed actions, crashes and slow steps, with the page and the state of the app, to plain files on this computer. Nothing is sent anywhere">
        <Toggle on={s.monitorOn} onChange={(v) => patchSettings({ monitorOn: v })} label="Background monitoring" />
      </Row>
      <Row title="What to record" hint="Everything includes slow steps and interface stalls">
        <Segmented
          label="What to record"
          value={s.monitorLevel}
          onChange={(v) => patchSettings({ monitorLevel: v })}
          options={[{ value: "error", label: "Errors" }, { value: "warn", label: "And warnings" }, { value: "all", label: "Everything" }]}
        />
      </Row>
      <Row title="Include private tabs" hint="When off, a private tab's address and title are left out of the logs">
        <Toggle on={s.monitorPrivate} onChange={(v) => patchSettings({ monitorPrivate: v })} label="Include private tabs" />
      </Row>
      <Row title="Size limit" hint="The oldest days are deleted when the logs grow past this">
        <input className="field" type="number" min={5} max={1000} style={{ width: 90 }} aria-label="Log size limit" value={cap} onChange={(e) => setCap(e.target.value)} onBlur={saveCap} onKeyDown={(e) => e.key === "Enter" && saveCap()} />
        <span>MB</span>
      </Row>
      <Row title="Log files" hint={status ? `${status.files} files, ${mb} MB. ${status.dir}` : "Not available here"}>
        <button className="btn" onClick={() => void call("monitor_open_folder")}>Open folder</button>
        <button className="btn" onClick={() => void call("monitor_clear").then(refresh)}>Clear</button>
      </Row>
    </>
  );
}
