import assert from "node:assert/strict";
import { test } from "node:test";
import { buildSendScript, promptHost } from "./providers.ts";

test("a prompt goes to an assistant or to the session's own site, nowhere else", () => {
  assert.equal(promptHost("https://claude.ai/new", "https://claude.ai/chat/1"), "claude.ai");
  assert.equal(promptHost("https://claude.ai/new"), "claude.ai");
  assert.equal(promptHost("https://www.my-ai.example/", "https://my-ai.example/c"), "my-ai.example");
  assert.equal(promptHost("https://claude.ai/new", "https://chatgpt.com/"), "chatgpt.com");
  assert.equal(promptHost("https://claude.ai/new", "https://forum.example/post"), null);
  assert.equal(promptHost("https://claude.ai/new", "https://claude.ai.evil.example/"), null);
});

test("the script does nothing on another site", async () => {
  const script = buildSendScript(undefined, "secret", "claude.ai");
  let looked = 0;
  const run = (hostname: string) =>
    new Function("location", "document", "setTimeout", `return ${script}`)({ hostname }, { querySelectorAll: () => (looked++, []) }, () => 0);
  await run("evil.example");
  assert.equal(looked, 0);
  void run("www.claude.ai");
  assert.ok(looked > 0);
});
