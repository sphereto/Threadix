import { useCallback, useEffect, useState } from "react";
import { Row, Segmented } from "../../components/Controls";
import { Flow } from "../../features/flow/Flow";
import { call } from "../../lib/tauri";
import { useApp } from "../../state/store";

type Site = {
  origin: string;
  jar: string;
  localItems: number;
  databases: number;
  skipped: string[];
  bytes: number;
  cookies: number;
  updatedAt: number;
};
type Range = "hour" | "day" | "week" | "all";

const RANGES: { value: Range; label: string }[] = [
  { value: "hour", label: "Last hour" },
  { value: "day", label: "24 hours" },
  { value: "week", label: "7 days" },
  { value: "all", label: "All time" },
];

const size = (n: number) => (n < 1024 ? `${n} B` : n < 1024 * 1024 ? `${Math.round(n / 1024)} KB` : `${(n / 1024 / 1024).toFixed(1)} MB`);
const count = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

/** Settings → Site data (T10). */
export default function SiteData() {
  const sessions = useApp((s) => s.ws.isolated);
  const [sites, setSites] = useState<Site[]>([]);
  const [range, setRange] = useState<Range>("hour");
  const [filter, setFilter] = useState("");
  /** The button waiting for a second press: "" is "clear by time", otherwise a site's address. */
  const [armed, setArmed] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  /** The step of the clear-data flow; null when it is closed. */
  const [step, setStep] = useState<number | null>(null);
  const [error, setError] = useState("");

  const load = useCallback(async () => {
    try {
      setSites(await call<Site[]>("site_data_list"));
    } catch (e) {
      setError(String(e));
    }
  }, []);
  useEffect(() => void load(), [load]);

  const clear = async (key: string, args: { origin?: string; range: Range }) => {
    if (armed !== key) return setArmed(key);
    await run(args);
  };
  const run = async (args: { origin?: string; range: Range }) => {
    setArmed(null);
    setBusy(true);
    setError("");
    try {
      await call("site_data_clear", args);
    } catch (e) {
      setError(String(e));
    }
    await load();
    setBusy(false);
  };

  const where = (jar: string) => (jar === "@shared" ? "Tabs" : (sessions.find((s) => s.id === jar)?.name ?? "Session"));
  const shown = sites.filter((s) => s.origin.toLowerCase().includes(filter.trim().toLowerCase()));

  return (
    <>
      <Row title="Clear browsing data" hint="Signs you out of sites whose data changed in this time, and removes their saved copies. Each such site is cleared completely. Reload open pages afterwards">
        <button className="btn" disabled={busy} onClick={() => (setArmed(null), setStep(0))}>Clear…</button>
      </Row>
      {step !== null && (
        <Flow
          title={step === 0 ? "Clear browsing data" : "This can’t be undone"}
          sub={step === 0 ? "Choose how far back to go." : "Sites whose data changed in this time are cleared completely, and you’re signed out of them. Reload open pages afterwards."}
          step={step}
          action={step === 0 ? "Continue" : "Clear data"}
          onNext={() => {
            if (step === 0) return setStep(1);
            setStep(null);
            void run({ range });
          }}
          onBack={step ? () => setStep(0) : undefined}
          onClose={() => setStep(null)}
        >
          {step === 0 && <Segmented<Range> label="Time range" value={range} options={RANGES} onChange={setRange} />}
        </Flow>
      )}
      {error && <div className="rw" role="alert"><small>{error}</small></div>}
      <Row title="Stored by sites" hint={sites.length ? "Saved copies are encrypted" : "Nothing saved yet"}>
        <input className="field" value={filter} placeholder="Find a site" aria-label="Find a site" onChange={(e) => setFilter(e.target.value)} />
      </Row>
      {shown.map((s) => {
        const key = `${s.jar} ${s.origin}`;
        const parts = [where(s.jar), count(s.cookies, "cookie"), count(s.localItems, "stored item"), count(s.databases, "database"), size(s.bytes)];
        if (s.skipped.length) parts.push(`not kept after lock: ${s.skipped.join(", ")}`);
        return (
          <Row key={key} title={s.origin} hint={parts.join(" · ")}>
            <button className="btn" disabled={busy} aria-label={`Clear data of ${s.origin}`} onClick={() => clear(key, { origin: s.origin, range: "all" })}>
              {armed === key ? "Confirm" : "Clear"}
            </button>
          </Row>
        );
      })}
    </>
  );
}
