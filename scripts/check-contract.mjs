// Keeps the backend/UI contract and the security boundary honest. Fails on any drift between:
//   1. src-tauri/build.rs            the command list (each gets an `allow-<command>` permission)
//   2. src-tauri/src/lib.rs          the commands actually registered with Tauri
//   3. src/**/*.ts(x)                the commands the interface calls
//   4. src-tauri/capabilities/*.json who is allowed to call what
// And one rule that must never break: web pages may call only the three `content_*` commands.
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";

const read = (f) => readFileSync(f, "utf8");
const walk = (d) => readdirSync(d).flatMap((n) => (statSync(path.join(d, n)).isDirectory() ? walk(path.join(d, n)) : [path.join(d, n)]));
const names = (re, text) => new Set([...text.matchAll(re)].map((m) => m[1]));
const hyphen = (s) => s.replaceAll("_", "-");

const buildRs = read("src-tauri/build.rs");
const manifest = names(/"([a-z_]+)"/g, buildRs.slice(buildRs.indexOf("COMMANDS"), buildRs.indexOf("];", buildRs.indexOf("COMMANDS"))));
const handlerBlock = read("src-tauri/src/lib.rs").match(/generate_handler!\[([\s\S]*?)\]/)?.[1] ?? "";
const registered = names(/\b\w+::([a-z_]+),/g, handlerBlock);
const uiSource = walk("src").filter((f) => /\.(ts|tsx)$/.test(f)).map(read).join("\n");
const called = names(/\bcall\b[^("'\n]*\(\s*["']([a-z_]+)["']/g, uiSource);

// Commands the interface answers itself until a thread adds the Rust version.
const localFile = "src/lib/ws-local.ts";
const local = existsSync(localFile) ? names(/^\s{4}([a-z_]+): command\(/gm, read(localFile)) : new Set();

const content = JSON.parse(read("src-tauri/capabilities/content.json")).permissions;
const ui = JSON.parse(read("src-tauri/capabilities/ui.json")).permissions.filter((p) => p.startsWith("allow-"));

const problems = [];
for (const c of manifest) if (!registered.has(c)) problems.push(`"${c}" is in build.rs but not registered in lib.rs`);
for (const c of registered) if (!manifest.has(c)) problems.push(`"${c}" is registered in lib.rs but missing from build.rs (it would have no permission)`);
for (const c of local) if (registered.has(c)) problems.push(`"${c}" has a Rust command now: remove it from ${localFile}`);
for (const c of called) if (!registered.has(c) && !local.has(c)) problems.push(`the interface calls "${c}", which no backend command provides`);

// Pages from the internet: exactly the content_* commands, nothing else.
const allowedForPages = new Set(["allow-content-report", "allow-content-shortcut", "allow-content-scroll"]);
for (const p of content) if (!allowedForPages.has(p)) problems.push(`SECURITY: capabilities/content.json lets web pages use "${p}"`);

// The trusted interface may use every non-content command, and only registered ones.
const uiExpected = new Set([...manifest].filter((c) => !c.startsWith("content_")).map((c) => `allow-${hyphen(c)}`));
for (const p of uiExpected) if (!ui.includes(p)) problems.push(`capabilities/ui.json is missing "${p}"`);
for (const p of ui) if (!uiExpected.has(p)) problems.push(`capabilities/ui.json grants "${p}", which is not a registered non-content command`);

if (problems.length) {
  console.error("Contract problems:\n  - " + problems.join("\n  - "));
  process.exit(1);
}
console.log(`Contract OK: ${manifest.size} commands registered and permissioned; the UI calls ${called.size} of them; web pages are limited to ${content.length}.`);
