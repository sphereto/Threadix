// Run: node --test src/features/lock/rules.test.mjs
import assert from "node:assert/strict";
import { test } from "node:test";
import { classify, clock, problem } from "./rules.ts";

test("six digits is a PIN, twelve characters is a passphrase, nothing else is allowed", () => {
  assert.equal(classify("123456"), "pin");
  assert.equal(classify("000000"), "pin");
  assert.equal(classify("correct horse battery"), "passphrase");
  assert.equal(classify("123456789012"), "passphrase");
  for (const bad of ["", "12345", "1234567", "abcdef", "short pass", "12345a"]) {
    assert.equal(classify(bad), null, JSON.stringify(bad));
  }
});

test("spaces count and nothing is trimmed", () => {
  assert.equal(classify("            "), "passphrase"); // twelve spaces: allowed, like Rust
  assert.equal(classify(" 12345"), null);
  assert.equal(classify("123456 "), null); // seven characters: not a PIN, too short for a passphrase
});

test("length is counted in characters, like Rust's chars().count()", () => {
  assert.equal(classify("ééééééééééé"), null); // 11
  assert.equal(classify("éééééééééééé"), "passphrase"); // 12
  assert.equal(classify("😀".repeat(12)), "passphrase"); // 12 code points, 24 UTF-16 units
  assert.equal(classify("😀".repeat(11)), null);
});

test("problem() explains a bad secret and is null for a good one", () => {
  assert.equal(problem("123456"), null);
  assert.match(problem("12"), /6-digit PIN/);
  assert.match(problem("12"), /12 characters/);
});

test("clock() formats the lockout countdown", () => {
  assert.equal(clock(30), "0:30");
  assert.equal(clock(5), "0:05");
  assert.equal(clock(90), "1:30");
  assert.equal(clock(3600), "60:00");
  assert.equal(clock(0.2), "0:01");
  assert.equal(clock(-3), "0:00");
});
