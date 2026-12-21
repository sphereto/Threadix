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

export function Segmented<T extends string | number>({
  value,
  options,
  onChange,
  label,
}: {
  value: T;
  options: { value: T; label: string }[];
  onChange: (v: T) => void;
  label: string;
}) {
  return (
    <div className="sg" role="radiogroup" aria-label={label}>
      {options.map((o) => (
        <button type="button" key={String(o.value)} role="radio" aria-checked={o.value === value} className={o.value === value ? "on" : ""} onClick={() => onChange(o.value)}>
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
