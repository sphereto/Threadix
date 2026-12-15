import { useCallback, useEffect, useState } from "react";
import { Row, Segmented } from "../../components/Controls";
import { call } from "../../lib/tauri";
import { kindName, siteName, sortChoices, type Decision, type SiteChoice } from "../../state/permissions";

/** Settings → Site permissions (T8): what sites have been allowed or blocked, with a way back. */
export default function SiteSettings() {
  const [choices, setChoices] = useState<SiteChoice[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setChoices(sortChoices(await call<SiteChoice[]>("site_settings_get")));
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  }, []);
  useEffect(() => void load(), [load]);

  const run = (job: Promise<unknown>) => job.then(load, (e) => setError(String(e)));
  const set = (c: SiteChoice, decision: Decision) => run(call("site_settings_set", { origin: c.origin, kind: c.kind, decision }));
  const resetSite = (origin: string) => run(call("site_settings_reset", { origin }));
  const resetAll = () => run(call("site_settings_reset", {}));

  const sites = [...new Set((choices ?? []).map((c) => c.origin))];
  return (
    <>
      <Row title="How sites are treated" hint="Camera, microphone, location, notifications and clipboard are asked about, and only on secure (https) sites. Autoplay is allowed. Anything else a site asks for is refused. Your answers are remembered here, encrypted, until you reset them." />
      {error && <div role="alert">{error}</div>}
      {choices !== null && sites.length === 0 && <Row title="No remembered choices" hint="When you choose Allow or Block for a site, it appears here." />}
      {sites.map((origin) => (
        <div key={origin}>
          <Row title={siteName(origin)}>
            <button className="btn" onClick={() => void resetSite(origin)}>Reset site</button>
          </Row>
          {(choices ?? []).filter((c) => c.origin === origin).map((c) => (
            <Row key={c.kind} title={kindName(c.kind)}>
              <Segmented<Decision>
                label={`${kindName(c.kind)} for ${siteName(origin)}`}
                value={c.decision}
                options={[{ value: "ask", label: "Ask" }, { value: "allow", label: "Allow" }, { value: "deny", label: "Block" }]}
                onChange={(d) => void set(c, d)}
              />
            </Row>
          ))}
        </div>
      ))}
      {sites.length > 0 && (
        <Row title="Reset everything" hint="Every site is asked about again.">
          <button className="btn" onClick={() => void resetAll()}>Reset all</button>
        </Row>
      )}
    </>
  );
}
