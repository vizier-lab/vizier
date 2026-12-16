import { describe, expect, it } from "vitest";
import { areaOf, canvasHeight, fillScale, fitScale, fitted, MOST_SCALE, panned, viewBox, zoomed } from "./diagramView";

const area = { x: 10, y: 20, width: 1000, height: 200 };
const canvas = { width: 532, height: canvasHeight(area, 532) };

describe("areaOf", () => {
  it("reads the viewBox", () => {
    expect(areaOf('<svg width="5" viewBox="10 20 1000 200">')).toEqual(area);
  });
  it("refuses markup with nothing to look through", () => {
    expect(areaOf("<svg>")).toBeNull();
    expect(areaOf('<svg viewBox="0 0 0 10">')).toBeNull();
    expect(areaOf('<svg viewBox="0 0 x 10">')).toBeNull();
  });
});

describe("the fitted view", () => {
  it("shows the whole drawing, in the middle", () => {
    expect(fitted(area, 0.5)).toEqual({ scale: 0.5, cx: 510, cy: 120 });
  });
  it("leaves a small drawing at its own size", () => {
    expect(fitScale({ x: 0, y: 0, width: 100, height: 50 }, 532)).toBe(1);
  });
  it("keeps a tall drawing within the tallest canvas", () => {
    expect(canvasHeight({ x: 0, y: 0, width: 100, height: 5000 }, 532)).toBe(460);
  });
  it("fits both ways full screen, growing a small drawing to twice its size", () => {
    expect(fillScale(area, { width: 564, height: 900 })).toBe(0.5);
    expect(fillScale(area, { width: 5000, height: 264 })).toBe(1);
    expect(fillScale({ x: 0, y: 0, width: 100, height: 50 }, { width: 1280, height: 800 })).toBe(2);
  });
});

describe("moving", () => {
  it("follows the hand at the current scale", () => {
    expect(panned(fitted(area, 0.5), area, -50, 10)).toEqual({ scale: 0.5, cx: 610, cy: 100 });
  });
  it("can't lose the drawing", () => {
    expect(panned(fitted(area, 0.5), area, 99999, 99999)).toMatchObject({ cx: 10, cy: 20 });
  });
});

describe("zooming", () => {
  it("keeps the point under the pointer where it is", () => {
    const at = { x: 400, y: 70 };
    const under = (v: { scale: number; cx: number; cy: number }) => [v.cx + (at.x - canvas.width / 2) / v.scale, v.cy + (at.y - canvas.height / 2) / v.scale];
    const before = fitted(area, 0.5);
    const after = zoomed(before, area, canvas, 0.5, 2, at);
    expect(after.scale).toBe(1);
    under(after).forEach((n, i) => expect(n).toBeCloseTo(under(before)[i]));
  });
  it("stops at the fitted size and at the largest", () => {
    const view = fitted(area, 0.5);
    expect(zoomed(view, area, canvas, 0.5, 0.1).scale).toBe(0.5);
    expect(zoomed(view, area, canvas, 0.5, 100).scale).toBe(MOST_SCALE);
  });
});

it("writes a viewBox the size of the canvas at that scale", () => {
  expect(viewBox({ scale: 2, cx: 50, cy: 50 }, { width: 100, height: 40 })).toBe("25 40 50 20");
});
