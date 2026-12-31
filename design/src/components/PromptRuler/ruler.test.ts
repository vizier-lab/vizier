import { describe, expect, it } from "vitest";
import { MAX_MARKS, PITCH, rowsAround, slotAt, slotDepth, slotMiddle, slotTop, thin, wheelSteps } from "./ruler";

describe("thin", () => {
  it("shows every prompt of a short conversation", () => {
    expect(thin(4, 2)).toEqual([0, 1, 2, 3]);
    expect(thin(1, 0)).toEqual([0]);
    expect(thin(0, 0)).toEqual([]);
  });

  it("covers a long one from end to end, with a mark for the prompt being read", () => {
    for (const keep of [0, 1, 411, 1238, 1239]) {
      const marks = thin(1240, keep);
      expect(marks).toHaveLength(MAX_MARKS);
      expect(marks).toContain(keep);
      expect([...marks].sort((a, b) => a - b)).toEqual(marks);
      expect(new Set(marks).size).toBe(MAX_MARKS);
    }
    expect(thin(1240, 600)[0]).toBe(0);
    expect(thin(1240, 600).at(-1)).toBe(1239);
  });

  it("never repeats a prompt just past the limit", () => {
    for (let keep = 0; keep < 14; keep += 1) expect(new Set(thin(14, keep)).size).toBe(MAX_MARKS);
  });
});

describe("the drum", () => {
  it("fills the ruler and closes up towards the ends", () => {
    expect(slotTop(0, 13)).toBeCloseTo(0);
    expect(slotTop(13, 13)).toBeCloseTo(13 * PITCH);
    const gap = (s: number) => slotTop(s + 1, 13) - slotTop(s, 13);
    expect(gap(0)).toBeLessThan(gap(6));
    expect(slotDepth(6, 13)).toBeCloseTo(1);
    expect(slotDepth(0, 13)).toBeLessThan(0.7);
  });

  it("finds the mark under the pointer where it is drawn", () => {
    for (let s = 0; s < 13; s += 1) expect(slotAt(slotMiddle(s, 13), 13)).toBe(s);
    expect(slotAt(-20, 13)).toBe(0);
    expect(slotAt(900, 13)).toBe(12);
  });
});

describe("rowsAround", () => {
  it("keeps the chosen row in the middle and uses the room an end leaves", () => {
    expect(rowsAround(100, 50, 8)).toEqual({ from: 46, to: 54 });
    expect(rowsAround(100, 0, 8)).toEqual({ from: 0, to: 8 });
    expect(rowsAround(100, 99, 8)).toEqual({ from: 91, to: 99 });
    expect(rowsAround(3, 1, 8)).toEqual({ from: 0, to: 2 });
  });
});

describe("wheelSteps", () => {
  it("counts a mouse notch as one prompt", () => {
    expect(wheelSteps(0, 3, 1).steps).toBe(1);
    expect(wheelSteps(0, -100, 0).steps).toBe(-1);
    expect(wheelSteps(0, 120, 0).steps).toBe(1);
    expect(wheelSteps(0, 360, 0).steps).toBe(3);
  });

  it("sums a trackpad's small deltas before stepping", () => {
    let carry = 0;
    let steps = 0;
    for (let i = 0; i < 11; i += 1) {
      const r = wheelSteps(carry, 4, 0);
      carry = r.carry;
      steps += r.steps;
    }
    expect(steps).toBe(0);
    expect(wheelSteps(carry, 4, 0).steps).toBe(1);
    expect(wheelSteps(carry, -4, 0).carry).toBe(-4);
  });
});
