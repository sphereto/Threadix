// Usage: node scripts/check-bundle.mjs <delivery.zip> <thread id>
// Fails if a delivery touches a file its thread does not own (scripts/ownership.json).
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";

const [zip, thread] = process.argv.slice(2);
const own = JSON.parse(readFileSync(new URL("./ownership.json", import.meta.url), "utf8"));
if (!zip || !own[thread] || thread === "shared") {
  console.error("usage: check-bundle.mjs <delivery.zip> <thread id in ownership.json>");
  process.exit(2);
}
const toRegex = (glob) =>
  new RegExp(
    "^" +
      glob
        .replace(/[.+^$()|[\]\\]/g, "\\$&")
        .replace(/\{([^}]+)\}/g, (_, a) => `(${a.split(",").join("|")})`)
        .replace(/\*\*/g, "\0")
        .replace(/\*/g, "[^/]*")
        .replaceAll("\0", ".*") +
      "$",
  );
const allowed = [...own.shared, ...own[thread]].map(toRegex);
const list = process.platform === "win32" ? ["tar", ["-tf", zip]] : ["unzip", ["-Z1", zip]];
const files = execFileSync(...list, { encoding: "utf8" })
  .split(/\r?\n/)
  .filter((f) => f && !f.endsWith("/"))
  .map((f) => f.replace(/^threadix\//, ""));
const bad = files.filter((f) => !allowed.some((r) => r.test(f)));
if (bad.length) {
  console.error(`${thread} may not change:\n  - ${bad.join("\n  - ")}`);
  process.exit(1);
}
console.log(`OK: ${files.length} files, all inside ${thread}'s ownership.`);
