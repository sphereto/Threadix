import { useEffect, useRef, useState } from "react";
import { call } from "../lib/tauri";
import { useFind } from "../state/find";
import { tabLabel } from "../state/native";
import { useApp } from "../state/store";

export function FindBar() {
  const { label, asked, count, unsupported, step } = useFind();
  const active = useApp((s) => s.activeId);
  const [q, setQ] = useState("");
  const last = useRef("");
  const input = useRef<HTMLInputElement>(null);
  const shown = !!label && (!label.startsWith("tab-") || label === tabLabel(active));

  // the page may have the keyboard: take it back before typing
  useEffect(() => {
    if (asked) void call("ui_focus").then(() => input.current?.select());
  }, [asked]);

  const find = (dir: 1 | -1) => {
    if (!q || !label) return;
    if (unsupported) void call("view_eval", { label, js: `window.find(${JSON.stringify(q)}, false, ${dir < 0}, true)` });
    else void call("view_find", { label, term: q, step: last.current === `${label}\n${q}` ? dir : 0 });
    last.current = `${label}\n${q}`;
  };
  // F3, Ctrl+G and their Shift versions, from anywhere
  const stepNow = useRef(find);
  stepNow.current = find;
  useEffect(() => {
    if (step.n) stepNow.current(step.dir);
  }, [step.n]); // eslint-disable-line react-hooks/exhaustive-deps

  if (!shown) return null;
  const close = () => {
    void call("view_find", { label, term: "", step: 0 });
    last.current = "";
    useFind.setState({ label: null, count: null });
  };
  return (
    <div className="findbar" role="search">
      <input
        ref={input}
        className="field"
        autoFocus
        aria-label="Find in page"
        placeholder="Find in page"
        value={q}
        onChange={(e) => setQ(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") find(e.shiftKey ? -1 : 1);
          else if (e.key === "Escape") close();
        }}
      />
      {count !== null && <span role="status">{count} found</span>}
      <button className="btn" onClick={() => find(-1)}>Previous</button>
      <button className="btn" onClick={() => find(1)}>Next</button>
      <button className="btn" aria-label="Close find" onClick={close}>×</button>
    </div>
  );
}
