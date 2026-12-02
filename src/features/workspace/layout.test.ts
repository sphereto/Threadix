import { describe, expect, it } from "vitest";
import type { Session } from "../../lib/api";
import { columnsFor, framesFor, visibleSessions, windowStart } from "./layout";

const s = (n: number): Session[] => Array.from({ length: n }, (_, i) => ({ id: `s-${i}`, title: `T${i}`, url: "https://x.com", isolation: "shared" as const }));

describe("windowStart", () => {
  it("keeps the active session on screen with minimal movement", () => {
    expect(windowStart(0, 0, 2, 5)).toBe(0);
    expect(windowStart(0, 1, 2, 5)).toBe(0);
    expect(windowStart(0, 2, 2, 5)).toBe(1);
    expect(windowStart(1, 0, 2, 5)).toBe(0);
    expect(windowStart(3, 4, 2, 5)).toBe(3);
  });
  it("clamps when the list shrinks or is small", () => {
    expect(windowStart(4, 0, 2, 3)).toBe(0);
    expect(windowStart(0, 0, 3, 2)).toBe(0);
    expect(windowStart(-3, 0, 1, 1)).toBe(0);
  });
});

describe("framesFor", () => {
  it("splits the area into equal columns with a gap", () => {
    const f = framesFor(visibleSessions(s(3), 0, 3), { x: 0, y: 88, w: 1000, h: 600 });
    expect(f).toHaveLength(3);
    expect(f.map((x) => x.x)).toEqual([0, 335, 671]);
    expect(f.every((x) => x.x + x.w <= 1000)).toBe(true);
    expect(f.every((x) => x.w === 329 && x.h === 600 && x.y === 88)).toBe(true);
  });
  it("returns nothing for no sessions or no space", () => {
    expect(framesFor([], { x: 0, y: 0, w: 100, h: 100 })).toEqual([]);
    expect(framesFor(s(1), { x: 0, y: 0, w: 0, h: 100 })).toEqual([]);
  });
});

describe("columnsFor", () => {
  it("maps presets", () => {
    expect([columnsFor("single"), columnsFor("split2"), columnsFor("split3")]).toEqual([1, 2, 3]);
  });
});
