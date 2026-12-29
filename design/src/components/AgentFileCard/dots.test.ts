import { describe, expect, it } from "vitest";
import { DOTS, FIELD_DOT, JOINED, MARK_DOT, OPEN_MS, openingOf } from "./dots";

describe("the back of an agent file's card", () => {
  it("has the whole mark on it, clear of the edges", () => {
    const mark = DOTS.filter((d) => d.mark);
    expect(mark).toHaveLength(28);
    expect(Math.min(...mark.map((d) => d.x))).toBe(240 - Math.max(...mark.map((d) => d.x)));
  });

  it("opens the mark first, and ends with every dot joined", () => {
    const early = DOTS.filter((d) => openingOf(d, 60) > 0);
    expect(early.length).toBeGreaterThan(0);
    expect(early.every((d) => d.mark)).toBe(true);
    expect(DOTS.every((d) => openingOf(d, OPEN_MS) === JOINED)).toBe(true);
  });

  it("starts each opening at the size of its dot, so nothing jumps", () => {
    const mark = DOTS.find((d) => d.mark && d.far < 1)!;
    expect(openingOf(mark, mark.far * 34 + 1)).toBeCloseTo(MARK_DOT, 0);
    expect(FIELD_DOT).toBeLessThan(MARK_DOT);
  });
});
