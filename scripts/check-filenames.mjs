// Fails if two files in one folder differ only by letter case, with or without the extension.
// Windows treats "./Toast" and "./toast" as the same import; Linux does not, so only this catches it there.
import { readdirSync } from "node:fs";
import { join, parse } from "node:path";

const problems = [];
function walk(dir) {
  const seen = new Map();
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, e.name);
    if (e.isDirectory()) walk(path);
    // modules are imported without their extension, so compare those by stem
    const key = (/\.(tsx?|jsx?|mjs)$/.test(e.name) ? parse(e.name).name : e.name).toLowerCase();
    if (seen.has(key)) problems.push(`${seen.get(key)}  <->  ${path}`);
    seen.set(key, path);
  }
}
for (const root of ["src", "tests", "scripts", "src-tauri/src", "crates"]) walk(root);

if (problems.length) {
  console.error(`File names that clash on Windows:\n  - ${problems.join("\n  - ")}`);
  process.exit(1);
}
console.log("File names OK.");
