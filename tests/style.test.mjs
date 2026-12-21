// Fails when a stylesheet uses a raw value where a design token exists. Rules: docs/DESIGN_SYSTEM.md
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import test from "node:test";

const files = readdirSync("src", { recursive: true })
  .map((f) => join("src", String(f)))
  .filter((f) => f.endsWith(".css") && !f.endsWith("tokens.css"));

// Colours that are not part of the theme: the mask gradient, the Windows close button and the toggle knob.
const COLOURS = new Set(["#000", "#c42b1c", "#fff"]);
const RADII = new Set(["0", "2px", "3px", "99px", "999px"]);

function problems(css) {
  const bad = [];
  for (const [, c] of css.matchAll(/(#[0-9a-fA-F]{3,8})\b(?=[^{}]*[;}])/g)) if (!COLOURS.has(c)) bad.push(`colour ${c}`);
  for (const m of css.matchAll(/(?:font-size:\s*|font:\s*\d{3} )([\d.]+)px/g)) if (Number(m[1]) <= 40) bad.push(`font size ${m[1]}px`);
  for (const [, w] of css.matchAll(/(?:font-weight:|font:)\s*(\d{3})\b/g)) if (!["400", "500", "600", "700"].includes(w)) bad.push(`font weight ${w}`);
  for (const [, v] of css.matchAll(/border-radius:\s*([^;}]+)/g))
    for (const part of v.trim().split(/\s+/)) if (/px$/.test(part) && !RADII.has(part)) bad.push(`radius ${part}`);
  return bad;
}

test("the check itself catches raw values", () => {
  assert.equal(problems(".a { color: #123456; font-size: 11px; border-radius: 10px; font-weight: 300; }").length, 4);
});

for (const f of files) test(`tokens only: ${f}`, () => assert.deepEqual(problems(readFileSync(f, "utf8")), []));
