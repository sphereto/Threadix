// Keeps the UI contract honest. Compares three views of the same interface and fails on any drift:
//   1. the Rust side:  commands registered in src-tauri/src/lib.rs, events emitted with emit_to("ui", ...)
//   2. the UI side:    commands called and events listened to in src/lib/api.ts
//   3. the docs:       every command and event named (in backticks) in docs/UI-CONTRACT.md
import { readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";

const read = (f) => readFileSync(f, "utf8");
const walk = (d) => readdirSync(d).flatMap((n) => (statSync(path.join(d, n)).isDirectory() ? walk(path.join(d, n)) : [path.join(d, n)]));
const all = (re, text) => [...text.matchAll(re)].map((m) => m[1]);

const rustCommands = new Set(all(/commands::\w+::(\w+),/g, read("src-tauri/src/lib.rs")));
const rustSources = walk("src-tauri/src").filter((f) => f.endsWith(".rs")).map(read).join("\n");
const rustEvents = new Set(all(/emit_to\(\s*"ui",\s*"([a-z-]+)"/g, rustSources));

const api = read("src/lib/api.ts");
const uiCommands = new Set(all(/\bcall\b[^(]*\(\s*"([a-z_]+)"/g, api));
const uiEvents = new Set(all(/listen<[^(]*\(\s*"([a-z-]+)"/g, api));

const doc = read("docs/UI-CONTRACT.md");
const documented = new Set(all(/`([a-z][a-z_-]+)`/g, doc));

const problems = [];
const diff = (label, a, b, an, bn) => {
  for (const x of a) if (!b.has(x)) problems.push(`${label} "${x}" is in ${an} but not in ${bn}`);
};
diff("command", rustCommands, uiCommands, "Rust (lib.rs)", "src/lib/api.ts");
diff("command", uiCommands, rustCommands, "src/lib/api.ts", "Rust (lib.rs)");
diff("event", rustEvents, uiEvents, "Rust (emit_to)", "src/lib/api.ts");
diff("event", uiEvents, rustEvents, "src/lib/api.ts", "Rust (emit_to)");
for (const x of [...rustCommands, ...rustEvents]) if (!documented.has(x)) problems.push(`"${x}" is not documented in docs/UI-CONTRACT.md`);

if (problems.length) {
  console.error("UI contract drift:\n  - " + problems.join("\n  - "));
  process.exit(1);
}
console.log(`UI contract OK: ${rustCommands.size} commands and ${rustEvents.size} events agree across Rust, api.ts and the docs.`);
