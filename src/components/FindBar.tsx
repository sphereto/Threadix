import { useEffect, useRef, useState } from "react";
import { call } from "../lib/tauri";
import { useFind } from "../state/find";
import { tabLabel } from "../state/native";
import { useApp } from "../state/store";

export function FindBar() {
  const { label, asked, count, index, unsupported, step } = useFind();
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
    clearTimeout(typing.current); // Enter before the pause ends searches once, not twice
    if (unsupported) void call("view_eval", { label, js: `window.find(${JSON.stringify(q)}, false, ${dir < 0}, true)` });
    else void call("view_find", { label, term: q, step: last.current === `${label}\n${q}` ? dir : 0 });
    last.current = `${label}\n${q}`;
  };
  // search while typing, as in Chrome (the older fallback would jump on every letter, so not there)
  const typing = useRef<ReturnType<typeof setTimeout>>(undefined);
  const change = (value: string) => {
    setQ(value);
    clearTimeout(typing.current);
    if (unsupported || !label) return;
    typing.current = setTimeout(() => {
      void call("view_find", { label, term: value, step: 0 });
      last.current = value ? `${label}\n${value}` : "";
      if (!value) useFind.setState({ count: null });
    }, 120);
  };
  // F3, Ctrl+G and their Shift versions, from anywhere
  const stepNow = useRef(find);
  stepNow.current = find;
  useEffect(() => {
    if (step.n) stepNow.current(step.dir);
  }, [step.n]); // eslint-disable-line react-hooks/exhaustive-deps

  if (!shown) return null;
  const close = () => {
    clearTimeout(typing.current);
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
        onChange={(e) => change(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") find(e.shiftKey ? -1 : 1);
          else if (e.key === "Escape") close();
        }}
      />
      {count !== null && <span role="status">{index > 0 ? `${index} of ${count}` : `${count} found`}</span>}
      <button className="btn" onClick={() => find(-1)}>Previous</button>
      <button className="btn" onClick={() => find(1)}>Next</button>
      <button className="btn" aria-label="Close find" onClick={close}>×</button>
    </div>
  );
}
