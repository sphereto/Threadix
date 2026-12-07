#!/usr/bin/env node
// Stamp one version into every place the app reads it from.
//   node scripts/set-version.mjs v1.2.3      (the leading "v" is optional)
import fs from "node:fs";

const version = (process.argv[2] ?? "").replace(/^v/, "");
if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(version)) {
  console.error(`Not a valid semver version: "${process.argv[2]}"  (expected e.g. v1.2.3 or 1.2.3-beta.1)`);
  process.exit(1);
}

const patchJson = (file, mutate) => {
  const json = JSON.parse(fs.readFileSync(file, "utf8"));
  mutate(json);
  fs.writeFileSync(file, JSON.stringify(json, null, 2) + "\n");
};

patchJson("package.json", (j) => (j.version = version));

// The single Rust version lives in the workspace root; every crate and tauri.conf.json inherit it.
const cargo = fs.readFileSync("Cargo.toml", "utf8");
if (!/(\[workspace\.package\][^[]*?version = ")[^"]*(")/s.test(cargo)) throw new Error("no [workspace.package] version in Cargo.toml");
fs.writeFileSync("Cargo.toml", cargo.replace(/(\[workspace\.package\][^[]*?version = ")[^"]*(")/s, `$1${version}$2`));

console.log(`Version set to ${version}`);
