import { expect, test } from "vitest";
import { rippleDelay } from "./DotGrid";

test("a ripple starts in the middle, is even all round, and is under way at once", () => {
  const at = (i: number) => parseFloat(rippleDelay(i));
  expect(at(27)).toBe(at(36));
  expect(at(0)).toBe(at(63));
  expect(at(27)).toBeLessThan(at(0));
  for (let i = 0; i < 64; i++) expect(at(i)).toBeLessThan(0);
});
