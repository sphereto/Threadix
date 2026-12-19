import { Monitoring } from "./Monitoring";
import { Speed } from "./Speed";
import { useEffect, useState } from "react";
import { Row } from "../../components/Controls";
import { call } from "../../lib/tauri";
import { patchSettings, useSettings } from "../../state/settings";

const MAX = 4096;

/** The size limit of the small log, in kilobytes. 0 means no log. */
function LogSize() {
  const saved = useSettings((s) => s.diagLogKilobytes);
  const [text, setText] = useState(String(saved));
  useEffect(() => setText(String(saved)), [saved]);
  const commit = () => {
    const n = Math.min(MAX, Math.max(0, Math.floor(Number(text))));
    if (text.trim() === "" || !Number.isFinite(n)) return setText(String(saved));
    setText(String(n));
    if (n !== saved) patchSettings({ diagLogKilobytes: n });
  };
  return (
    <Row title="Event log size" hint="A short list of what happened (locked, a page crashed, a save failed), with no addresses or names. It never grows past about twice this size. 0 means no log">
      <input className="field" type="number" min={0} max={MAX} step={1} style={{ width: 90 }} aria-label="Event log size (kilobytes)" value={text}
        onChange={(e) => setText(e.target.value)} onBlur={commit} onKeyDown={(e) => e.key === "Enter" && commit()} />
      <span>KB</span>
    </Row>
  );
}

/** Settings → Diagnostics (T07). */
export default function Diagnostics() {
  const [report, setReport] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const copy = async () => {
    setBusy(true);
    setNote(null);
    try {
      const text = await call<string>("diag_report");
      try {
        await navigator.clipboard.writeText(text);
        setReport(null);
        setNote("Copied. It has no web addresses, page titles, names or saved data.");
      } catch {
        // The clipboard can refuse; show the text so it can be copied by hand.
        setReport(text);
        setNote("Could not use the clipboard. Select the text below and copy it.");
      }
    } catch (e) {
      setNote(`Could not make the report: ${String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <Monitoring />
      <Speed />
      <Row title="Copy diagnostics" hint="A short report for support: versions, settings, counts and recent events. It contains no web addresses, page titles, names or saved data">
        <button className="btn" onClick={() => void copy()} disabled={busy}>{busy ? "Working…" : "Copy"}</button>
        {note && <span role="status" style={{ marginLeft: 8 }}>{note}</span>}
      </Row>
      {report !== null && (
        <textarea className="field" readOnly rows={14} value={report} aria-label="Diagnostics report" style={{ width: "100%", fontFamily: "var(--mono, monospace)", fontSize: 12 }} onFocus={(e) => e.currentTarget.select()} />
      )}
      <LogSize />
    </>
  );
}
