import type { ReactNode } from "react";
import { ACCENTS } from "../types";

export function Row({ title, hint, children }: { title: string; hint?: string; children?: ReactNode }) {
  return (
    <div className="rw">
      <div>
        <b>{title}</b>
        <small>{hint}</small>
      </div>
      {children}
    </div>
  );
}

/** Connected buttons of which exactly one is on. For two to six short choices; `fill` shares the width evenly. */
export function Segmented<T extends string | number>({
  value,
  options,
  onChange,
  label,
  fill,
}: {
  value: T;
  options: { value: T; label: string }[];
  onChange: (v: T) => void;
  label: string;
  fill?: boolean;
}) {
  const at = options.findIndex((o) => o.value === value);
  // as with any radio group: Tab reaches the chosen one, arrows choose another
  const onKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const step = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
    if (!step) return;
    e.preventDefault();
    e.stopPropagation();
    const to = (Math.max(at, 0) + step + options.length) % options.length;
    onChange(options[to].value);
    (e.currentTarget.children[to] as HTMLElement).focus();
  };
  return (
    <div className={`sg${fill ? " fill" : ""}`} role="radiogroup" aria-label={label} onKeyDown={onKeyDown}>
      {options.map((o, i) => (
        <button type="button" key={String(o.value)} role="radio" aria-checked={i === at} tabIndex={i === Math.max(at, 0) ? 0 : -1} className={i === at ? "on" : ""} onClick={() => onChange(o.value)}>
          {o.label}
        </button>
      ))}
    </div>
  );
}

export function Toggle({ on, onChange, label }: { on: boolean; onChange: (v: boolean) => void; label: string }) {
  return <button type="button" className={`tg${on ? " on" : ""}`} role="switch" aria-checked={on} aria-label={label} onClick={() => onChange(!on)} />;
}

const ACCENT_NAMES: Record<string, string> = {
  "#7f1d2d": "Maroon", "#a9b4ff": "Periwinkle", "#d4a27f": "Clay", "#7fd1b0": "Mint", "#e6a1c0": "Rose", "#e0cf8a": "Sand",
};

export function Swatches({ value, onChange }: { value: string; onChange: (c: string) => void }) {
  return (
    <div className="sw" role="radiogroup" aria-label="Accent color">
      {ACCENTS.map((c) => (
        <button type="button"
          key={c}
          role="radio"
          aria-checked={c === value}
          aria-label={ACCENT_NAMES[c] ?? c}
          title={ACCENT_NAMES[c] ?? c}
          className={c === value ? "on" : ""}
          style={{ background: c }}
          onClick={() => onChange(c)}
        />
      ))}
    </div>
  );
}
