import { describe, expect, it } from "vitest";
import { keyInput, modifiers, mouseButton, pagePoint, viewSize } from "./pageInput";

const none = { altKey: false, ctrlKey: false, metaKey: false, shiftKey: false };

describe("pageInput", () => {
  it("maps a point on the drawn page to the page's pixels", () => {
    const box = { left: 100, top: 50, width: 500, height: 320 };
    const page = { width: 1000, height: 640 };
    expect(pagePoint({ x: 350, y: 210 }, box, page)).toEqual({ x: 500, y: 320 });
    expect(pagePoint({ x: 0, y: 9999 }, box, page)).toEqual({ x: 0, y: 640 });
  });

  it("types characters and turns held shortcuts into keys only", () => {
    expect(keyInput({ ...none, key: "a", code: "KeyA", keyCode: 65 }, "down")).toMatchObject({ text: "a", modifiers: 0 });
    expect(keyInput({ ...none, metaKey: true, key: "v", code: "KeyV", keyCode: 86 }, "down")).toMatchObject({ text: undefined, modifiers: 4 });
    expect(keyInput({ ...none, key: "Enter", code: "Enter", keyCode: 13 }, "down").text).toBe("\r");
    expect(keyInput({ ...none, key: "a", code: "KeyA", keyCode: 65 }, "up").text).toBeUndefined();
  });

  it("names buttons and modifiers as the browser does", () => {
    expect([0, 1, 2, 5].map(mouseButton)).toEqual(["left", "middle", "right", "none"]);
    expect(modifiers({ altKey: true, ctrlKey: true, metaKey: true, shiftKey: true })).toBe(15);
  });

  it("sizes the picture to the largest place it is drawn, in device pixels", () => {
    expect(viewSize([{ width: 640, height: 410 }, { width: 1000, height: 640 }], 2)).toEqual({ width: 2000, height: 1280 });
    expect(viewSize([{ width: 640.4, height: 409.6 }, undefined], 1)).toEqual({ width: 640, height: 410 });
    expect(viewSize([undefined, { width: 0, height: 0 }], 2)).toBeUndefined();
  });
});
