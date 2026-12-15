import { test } from "node:test";
import assert from "node:assert/strict";
import { dequeue, enqueue, kindName, question, siteName, sortChoices, type PermissionRequest } from "./permissions.ts";

const req = (id: number, kind = "camera", origin = "https://meet.example"): PermissionRequest => ({ id, label: "tab-1", origin, kind });

test("requests are asked in the order they came and never twice", () => {
  let q: PermissionRequest[] = [];
  q = enqueue(q, req(1));
  q = enqueue(q, req(2, "microphone"));
  q = enqueue(q, req(1));
  assert.deepEqual(q.map((r) => r.id), [1, 2]);
});

test("an answered or withdrawn request leaves the queue and the others stay", () => {
  const q = [req(1), req(2), req(3)];
  assert.deepEqual(dequeue(q, 2).map((r) => r.id), [1, 3]);
  assert.deepEqual(dequeue(q, 99).map((r) => r.id), [1, 2, 3]);
  assert.deepEqual(dequeue([], 1), []);
});

test("the question names the site and what it wants", () => {
  assert.equal(question(req(1, "camera")), "meet.example wants to use your camera");
  assert.equal(question(req(1, "geolocation")), "meet.example wants to know your location");
  assert.equal(question(req(1, "clipboard")), "meet.example wants to read what you copied");
  assert.equal(question(req(1, "weird")), "meet.example wants to use weird");
});

test("a site is shown as its host, and a plain-http one says so", () => {
  assert.equal(siteName("https://meet.example"), "meet.example");
  assert.equal(siteName("https://meet.example:8443"), "meet.example:8443");
  assert.equal(siteName("http://localhost:3000"), "http://localhost:3000");
  assert.equal(siteName("not a url"), "not a url");
});

test("permissions have readable names", () => {
  assert.equal(kindName("geolocation"), "Location");
  assert.equal(kindName("camera"), "Camera");
  assert.equal(kindName("other"), "other");
});

test("remembered choices are listed by site, then in a fixed order of kinds", () => {
  const sorted = sortChoices([
    { origin: "https://b.example", kind: "camera", decision: "allow" },
    { origin: "https://a.example", kind: "notifications", decision: "deny" },
    { origin: "https://a.example", kind: "camera", decision: "allow" },
    { origin: "https://a.example", kind: "autoplay", decision: "deny" },
  ]);
  assert.deepEqual(sorted.map((c) => `${c.origin} ${c.kind}`), [
    "https://a.example camera",
    "https://a.example notifications",
    "https://a.example autoplay",
    "https://b.example camera",
  ]);
});
