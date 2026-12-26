import assert from "node:assert/strict";
import { mkdtempSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { test } from "node:test";
import { mergeHistory, parseChromeHistory } from "./chromeHistory.ts";

const chromeTime = (ms: number) => (BigInt(ms) + 11_644_473_600_000n) * 1000n;

function historyFile(rows: number, now: number): Uint8Array {
  const path = join(mkdtempSync(join(tmpdir(), "tx-")), "History");
  const db = new DatabaseSync(path);
  db.exec("CREATE TABLE meta(key TEXT, value TEXT); CREATE TABLE urls(id INTEGER PRIMARY KEY AUTOINCREMENT,url LONGVARCHAR,title LONGVARCHAR,visit_count INTEGER DEFAULT 0 NOT NULL,typed_count INTEGER DEFAULT 0 NOT NULL,last_visit_time INTEGER NOT NULL,hidden INTEGER DEFAULT 0 NOT NULL)");
  const add = db.prepare("INSERT INTO urls(url,title,visit_count,typed_count,last_visit_time,hidden) VALUES (?,?,?,?,?,?)");
  for (let i = 0; i < rows; i++) add.run(`https://site${i}.example/page`, `Page ${i} é`, i % 7, i % 3 === 0 ? 1 : 0, chromeTime(now - i * 1000), 0);
  // long enough to spill onto overflow pages
  add.run("https://long.example/" + "a".repeat(1500), "t".repeat(9000), 3, 0, chromeTime(now), 0);
  add.run("chrome://settings", "not the web", 1, 0, chromeTime(now), 0);
  add.run("https://hidden.example/", "hidden", 1, 0, chromeTime(now), 1);
  db.close();
  return new Uint8Array(readFileSync(path));
}

test("reads a history database spanning many pages", () => {
  const now = Date.now();
  const got = parseChromeHistory(historyFile(3000, now));
  assert.equal(got.length, 3001);
  const first = got.find((h) => h.url === "https://site0.example/page")!;
  assert.deepEqual({ ...first }, { url: "https://site0.example/page", title: "Page 0 é", ts: now, visits: 3 });
  assert.equal(got[got.length - 1].title, "t".repeat(300));
});

test("refuses other files", () => {
  assert.throws(() => parseChromeHistory(new TextEncoder().encode("<html>".repeat(40))), /history file/i);
});

test("merging keeps the most used, newest first, and is safe to repeat", () => {
  const now = Date.now();
  const h = (url: string, visits: number, ts: number) => ({ url, title: url, visits, ts });
  const once = mergeHistory([h("https://mine/", 1, now)], [h("https://often/", 50, now - 5000), h("https://rare/", 1, now - 400 * 86_400_000), h("https://mine/", 4, now - 9)], 2, now);
  assert.deepEqual(once.map((x) => [x.url, x.visits]), [["https://mine/", 4], ["https://often/", 50]]);
  assert.deepEqual(mergeHistory(once, once, 2, now), once);
});
