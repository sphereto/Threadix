import { describe, expect, it } from "vitest";
import { shortcutFor, stepTab } from "./shortcuts";

const key = (k: string, mods: Partial<{ ctrlKey: boolean; shiftKey: boolean; altKey: boolean; metaKey: boolean }> = {}) => ({
  key: k,
  ctrlKey: true,
  shiftKey: false,
  altKey: false,
  metaKey: false,
  ...mods,
});

describe("shortcutFor", () => {
  it("maps the supported shortcuts", () => {
    expect(shortcutFor(key("t"))).toEqual({ action: "new_tab" });
    expect(shortcutFor(key("h"))).toEqual({ action: "history" });
    expect(shortcutFor(key("l"))).toEqual({ action: "focus_address" });
    expect(shortcutFor(key("L", { shiftKey: true }))).toEqual({ action: "lock" });
    expect(shortcutFor(key("Tab"))).toEqual({ action: "next_tab" });
    expect(shortcutFor(key("Tab", { shiftKey: true }))).toEqual({ action: "prev_tab" });
    expect(shortcutFor(key("3"))).toEqual({ action: "select_tab", index: 2 });
  });
  it("leaves everything else to the page", () => {
    expect(shortcutFor(key("t", { shiftKey: true }))).toBeNull(); // reopen closed tab
    expect(shortcutFor(key("0"))).toBeNull();
    expect(shortcutFor(key("w"))).toBeNull(); // closing is never a shortcut
    expect(shortcutFor(key("H", { shiftKey: true }))).toBeNull();
    expect(shortcutFor(key("t", { altKey: true }))).toBeNull();
    expect(shortcutFor(key("t", { ctrlKey: false }))).toBeNull();
    expect(shortcutFor(key("F5"))).toBeNull();
  });
});

describe("stepTab", () => {
  const ids = ["a", "b", "c"];
  it("wraps in both directions", () => {
    expect(stepTab(ids, "a", 1)).toBe("b");
    expect(stepTab(ids, "c", 1)).toBe("a");
    expect(stepTab(ids, "a", -1)).toBe("c");
  });
  it("handles empty lists and unknown active ids", () => {
    expect(stepTab([], null, 1)).toBeNull();
    expect(stepTab(ids, "zzz", 1)).toBe("a");
    expect(stepTab(ids, null, -1)).toBe("a");
  });
});
