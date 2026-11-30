import { describe, expect, it } from "vitest";
import { moveItem } from "./order";

describe("moveItem", () => {
  it("moves forward and backward", () => {
    expect(moveItem(["a", "b", "c", "d"], 0, 2)).toEqual(["b", "c", "a", "d"]);
    expect(moveItem(["a", "b", "c", "d"], 3, 0)).toEqual(["d", "a", "b", "c"]);
  });
  it("clamps and ignores bad input without mutating", () => {
    const l = ["a", "b", "c"];
    expect(moveItem(l, 0, 99)).toEqual(["b", "c", "a"]);
    expect(moveItem(l, 1, -5)).toEqual(["b", "a", "c"]);
    expect(moveItem(l, 9, 0)).toEqual(l);
    expect(moveItem([], 0, 0)).toEqual([]);
    expect(l).toEqual(["a", "b", "c"]);
  });
});
