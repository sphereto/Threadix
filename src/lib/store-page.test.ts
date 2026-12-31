import assert from "node:assert/strict";
import { test } from "node:test";
import { describeAccess, storeExtension } from "./store-page.ts";

const ID = "ddkjiahejlhfcafbddmgiahcphecmpfh";

test("only an extension's own page in the store offers to add it", () => {
  assert.equal(storeExtension(`https://chromewebstore.google.com/detail/ublock-origin-lite/${ID}?hl=en`), ID);
  assert.equal(storeExtension(`https://chromewebstore.google.com/detail/${ID}`), ID);
  assert.equal(storeExtension(`https://chrome.google.com/webstore/detail/x/${ID}`), ID);
  for (const u of ["https://chromewebstore.google.com/", `https://chromewebstore.google.com.evil.example/detail/x/${ID}`, `http://chromewebstore.google.com/detail/x/${ID}`, `https://example.com/?u=https://chromewebstore.google.com/detail/x/${ID}`, `https://chromewebstore.google.com/detail/x/${ID}q`])
    assert.equal(storeExtension(u), null, u);
});

test("access is put in words, the widest first", () => {
  assert.deepEqual(describeAccess(["storage", "cookies"], ["https://a.example/*", "*://*/*"]), ["Read and change everything on every site", "Read and change cookies"]);
  assert.deepEqual(describeAccess([], ["https://*.a.example/*", "https://a.example/x", "https://b.example/*"]), ["Read and change pages on a.example, b.example"]);
  assert.deepEqual(describeAccess(["storage"], []), []);
  assert.deepEqual(describeAccess(["declarativeNetRequest", "declarativeNetRequestWithHostAccess"], []), ["Block requests on pages"]);
});
