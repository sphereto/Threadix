import { useState } from "react";
import { create } from "zustand";
import { Segmented } from "../../components/Controls";
import { patchSettings, useSettings } from "../../state/settings";
import type { EngineId, Settings } from "../../types";
import { Flow } from "./Flow";

/** Set once, when the first lock has just been created: that is the first launch. */
export const useWelcome = create<{ open: boolean }>(() => ({ open: false }));

export function Welcome() {
  const open = useWelcome((s) => s.open);
  return open ? <Steps /> : null;
}

function Steps() {
  const s = useSettings();
  const [i, setI] = useState(0);
  const done = () => useWelcome.setState({ open: false });
  const steps = [
    { title: "Choose a look", sub: "You can change this later in Settings.", field: <Segmented<Settings["theme"]> label="Theme" value={s.theme} onChange={(theme) => patchSettings({ theme })} options={[{ value: "oled", label: "OLED" }, { value: "dim", label: "Dim" }, { value: "light", label: "Light" }]} /> },
    { title: "Search engine", sub: "Used when you type something that isn’t an address.", field: <Segmented<EngineId> label="Search engine" value={s.searchEngine} onChange={(searchEngine) => patchSettings({ searchEngine })} options={[{ value: "duckduckgo", label: "DuckDuckGo" }, { value: "brave", label: "Brave" }, { value: "google", label: "Google" }, { value: "bing", label: "Bing" }]} /> },
    { title: "Your name", sub: "Optional. Shown in the New Tab greeting.", field: <input className="field" aria-label="Your name" placeholder="Name" value={s.userName} onChange={(e) => patchSettings({ userName: e.target.value })} /> },
  ];
  const last = i === steps.length - 1;
  return (
    <Flow title={steps[i].title} sub={steps[i].sub} step={i} action={last ? "Start browsing" : "Continue"} leaveLabel="Skip setup" onNext={() => (last ? done() : setI(i + 1))} onBack={i ? () => setI(i - 1) : undefined} onClose={done}>
      {steps[i].field}
    </Flow>
  );
}
