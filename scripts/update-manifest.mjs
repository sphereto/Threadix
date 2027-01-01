// Checks the signature on the installer in <folder> exactly as an installed Threadix will, and writes
// latest.json, the file those copies look at. Fails rather than publish an update they would refuse.
//   THREADIX_UPDATE_KEY=... node scripts/update-manifest.mjs <folder> <version>
import { createHash, createPublicKey, verify } from "node:crypto";
import { readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const fail = (why) => {
  console.error(`::error::${why}`);
  process.exit(1);
};
const [folder, version] = process.argv.slice(2);
const installers = readdirSync(folder).filter((f) => f.endsWith("-setup.exe"));
if (installers.length !== 1) fail(`expected one installer, found: ${installers.join(", ") || "none"}`);
const file = installers[0];
if (!/^[A-Za-z0-9._+-]+$/.test(file) || !file.includes(version)) fail(`unexpected installer name for ${version}: ${file}`);

// Both are the text of a minisign file, in base64. A key: "Ed", 8 bytes of id, 32 of key.
const lines = (b64) => Buffer.from(b64.trim(), "base64").toString("utf8").split("\n");
const key = Buffer.from(lines(process.env.THREADIX_UPDATE_KEY ?? "")[1] ?? "", "base64");
if (key.length !== 42) fail("UPDATE_PUBLIC_KEY is not a public key. It is the whole content of the .pub file.");
const publicKey = createPublicKey({ format: "jwk", key: { kty: "OKP", crv: "Ed25519", x: key.subarray(10).toString("base64url") } });

const signature = readFileSync(join(folder, `${file}.sig`), "utf8").trim();
const [, body, comment, whole] = lines(signature);
const sig = Buffer.from(body, "base64");
if (!sig.subarray(2, 10).equals(key.subarray(2, 10))) fail("The private and the public key do not belong together. Installed copies would refuse this update.");
const hash = createHash("blake2b512").update(readFileSync(join(folder, file))).digest();
const said = comment.replace(/^trusted comment: /, "");
if (
  sig.subarray(0, 2).toString() !== "ED" ||
  !verify(null, hash, publicKey, sig.subarray(10)) ||
  !verify(null, Buffer.concat([sig.subarray(10), Buffer.from(said)]), publicKey, Buffer.from(whole, "base64"))
)
  fail("The signature on the installer is not valid.");
if (!said.split("\t").includes(`version:${version}`)) fail(`The signature is not for version ${version}: ${said}`);

writeFileSync(join(folder, "latest.json"), JSON.stringify({ version, file, signature }, null, 2) + "\n");
rmSync(join(folder, `${file}.sig`)); // it is in latest.json
console.log(`latest.json: ${version}, ${file}, signature checked`);
