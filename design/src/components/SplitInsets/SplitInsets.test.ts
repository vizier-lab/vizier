import { describe, expect, it } from "vitest";
import { clampSide } from "./SplitInsets";

describe("clampSide", () => {
  it("holds the side panel at its least width", () => {
    expect(clampSide(100, 1400, 320, 560)).toBe(320);
  });
  it("leaves the page its least width and the gap", () => {
    expect(clampSide(2000, 1400, 320, 560)).toBe(1400 - 16 - 560);
  });
  it("keeps a width in range", () => {
    expect(clampSide(380.4, 1400, 320, 560)).toBe(380);
  });
  it("gives the side its least width when both cannot fit", () => {
    expect(clampSide(500, 700, 320, 560)).toBe(320);
  });
});
