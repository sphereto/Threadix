// Text and focus-ring contrast (WCAG 2.2) for every theme and accent, read from the real tokens.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { hiFor, inkFor } from "../src/lib/accent.ts";

const css = readFileSync("src/styles/tokens.css", "utf8");
const ACCENTS = [...readFileSync("src/types.ts", "utf8").match(/ACCENTS = \[([^\]]+)\]/)[1].matchAll(/#\w{6}/g)].map((m) => m[0]);
const block = (sel) => Object.fromEntries([...css.slice(css.indexOf(sel)).split("}")[0].matchAll(/--([\w-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]));
const root = block(":root {\n  --ac");
const THEMES = { oled: root, dim: { ...root, ...block(':root[data-theme="dim"]') }, light: { ...root, ...block(':root[data-theme="light"]') } };

function rgb(c) {
  if (c.startsWith("#")) return [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16) / 255);
  const [h, s, l] = c.match(/[\d.]+/g).map(Number);
  const a = (s / 100) * Math.min(l / 100, 1 - l / 100);
  return [0, 8, 4].map((n) => { const k = (n + h / 30) % 12; return l / 100 - a * Math.max(-1, Math.min(k - 3, 9 - k, 1)); });
}
const lum = (c) => rgb(c).map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)).reduce((t, v, i) => t + v * [0.2126, 0.7152, 0.0722][i], 0);
const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };
const mix = (a, b, p) => "#" + rgb(a).map((v, i) => Math.round((v * p + rgb(b)[i] * (1 - p)) * 255).toString(16).padStart(2, "0")).join("");

const need = (min, fg, bg, what) => assert.ok(ratio(fg, bg) >= min, `${what}: ${ratio(fg, bg).toFixed(2)}:1, needs ${min}:1`);

for (const [name, t] of Object.entries(THEMES)) {
  test(`${name}: text`, () => {
    for (const fg of ["tx", "tx2", "tx3"]) for (const bg of ["bg", "s1", "s2", "s3"]) need(4.5, t[fg], t[bg], `--${fg} on --${bg}`);
  });
  for (const ac of ACCENTS) {
    test(`${name}: accent ${ac}`, () => {
      const light = name === "light";
      const strong = light ? mix(ac, "#101018", Number(t["ac-text"].match(/(\d+)%/)[1]) / 100) : (hiFor(ac, 68) ?? ac);
      // the ring colour: the light theme uses the darker text accent, so pale accents stay visible
      const ring = light ? strong : (hiFor(ac, 46) ?? ac);
      need(4.5, inkFor(ac), ac, "label on an accent button");
      need(4.5, strong, t.bg, "accent text on the page");
      need(3, ring, t.bg, "focus ring on the page");
      need(3, ring, t.s1, "focus ring on a card");
    });
  }
}
