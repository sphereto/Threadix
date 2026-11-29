// Fails if the versions disagree, or (given a tag like v1.2.3) if the tag doesn't match them.
import { readFileSync } from "node:fs";

const cargo = readFileSync("Cargo.toml", "utf8").match(/\[workspace\.package\][^[]*?version\s*=\s*"([^"]+)"/s)?.[1];
const pkg = JSON.parse(readFileSync("package.json", "utf8")).version;
const tag = process.argv[2]?.replace(/^v/, "");

const found = { "Cargo.toml": cargo, "package.json": pkg, ...(tag ? { tag } : {}) };
const distinct = new Set(Object.values(found));
if (distinct.size !== 1 || distinct.has(undefined)) {
  console.error("Version mismatch:", found);
  process.exit(1);
}
console.log(`Version ${cargo} is consistent.`);
