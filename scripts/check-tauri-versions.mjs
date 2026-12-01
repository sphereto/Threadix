// The Tauri CLI refuses to build when the Rust crate and the npm API package differ in major.minor
// (for example crate 2.12.x with @tauri-apps/api 2.13.x). Catch that in CI, before the slow build.
import { readFileSync } from "node:fs";

const crate = readFileSync("Cargo.lock", "utf8").match(/\[\[package\]\]\nname = "tauri"\nversion = "([^"]+)"/)?.[1];
const lock = JSON.parse(readFileSync("package-lock.json", "utf8")).packages;
const npm = { api: lock["node_modules/@tauri-apps/api"]?.version, cli: lock["node_modules/@tauri-apps/cli"]?.version };

const minor = (v) => v?.split(".").slice(0, 2).join(".");
const bad = Object.entries(npm).filter(([, v]) => minor(v) !== minor(crate));
if (!crate || bad.length) {
  console.error(`Tauri versions disagree: crate tauri ${crate}, @tauri-apps/api ${npm.api}, @tauri-apps/cli ${npm.cli}.`);
  console.error("Keep package.json's @tauri-apps/* on the same major.minor as the tauri crate in Cargo.lock, then run: npm install");
  process.exit(1);
}
console.log(`Tauri crate ${crate} matches @tauri-apps/api ${npm.api} and cli ${npm.cli}.`);
