import { useEffect, useState } from "react";
import { Row } from "../../components/Controls";
import { patchSettings, useSettings } from "../../state/settings";

const MAX = 1440;
type Key = "autoLockMinutes" | "lockWaitMinutes" | "suspendAfterMinutes" | "unloadAfterMinutes";

function Minutes({ name, title, hint }: { name: Key; title: string; hint: string }) {
  const saved = useSettings((s) => s[name]);
  const [text, setText] = useState(String(saved));
  useEffect(() => setText(String(saved)), [saved]);
  const commit = () => {
    const n = Math.min(MAX, Math.max(0, Math.floor(Number(text))));
    if (text.trim() === "" || !Number.isFinite(n)) return setText(String(saved));
    setText(String(n));
    if (n !== saved) patchSettings({ [name]: n });
  };
  return (
    <Row title={title} hint={hint}>
      <input className="field" type="number" min={0} max={MAX} step={1} style={{ width: 90 }} aria-label={`${title} (minutes)`} value={text}
        onChange={(e) => setText(e.target.value)} onBlur={commit} onKeyDown={(e) => e.key === "Enter" && commit()} />
      <span>min</span>
    </Row>
  );
}

/** Settings → Power (T07). 0 means never. */
export default function Power() {
  return (
    <>
      <Minutes name="autoLockMinutes" title="Lock when idle" hint="Only when a password is set. Locks after this long without keyboard or mouse input, unless something is playing sound. 0 means never" />
      <Minutes name="lockWaitMinutes" title="Wait for saving before locking" hint="If saving is failing (a drive pulled out, a full disk) when the idle lock is due, Threadix waits this long for it to work again, so your latest changes are not lost, then locks anyway. Locking yourself is never delayed. 0 means lock at once" />
      <Minutes name="suspendAfterMinutes" title="Pause hidden pages" hint="Background tabs and closed sessions stop running after this long, and resume when shown. Pinned tabs and pages playing sound keep running. 0 means never" />
      <Minutes name="unloadAfterMinutes" title="Unload hidden pages" hint="Frees their memory. Logins are kept, and the page loads again when shown. Never sooner than pausing. 0 means never" />
    </>
  );
}
