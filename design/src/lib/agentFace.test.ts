// lint-tokens-exempt: the colors are the test data for the contrast rules.
import { describe, expect, it } from "vitest";
import { AGENT_SLOTS, contrastRatio, dotColor, dotContrast, mixHex, newSeed, plainSigil, randomSlot, resolveProfile, themeEnds, toneRamp } from "./agentFace";

const WHITE = "#ffffff";
const INK = "#111114";

describe("the dot rule", () => {
  it("takes the theme's lightest, and its darkest only when the lightest falls under 3:1", () => {
    // Blue is dark enough for white dots; a bright yellow is not, so it flips to the ink.
    expect(dotColor("#3366cc", WHITE, INK)).toBe(WHITE);
    expect(dotColor("#e0b000", WHITE, INK)).toBe(INK);
    expect(contrastRatio(WHITE, "#e0b000")).toBeLessThan(3);
  });

  it("names the lighter of ground and text as lightest, in either mode", () => {
    expect(themeEnds({ ground: WHITE, text: INK })).toEqual({ light: WHITE, dark: INK });
    expect(themeEnds({ ground: "#0b0b0c", text: "#ededef" })).toEqual({ light: "#ededef", dark: "#0b0b0c" });
  });

  it("reports the contrast the chosen dots reach", () => {
    expect(dotContrast("#3366cc", WHITE, INK)).toBeGreaterThanOrEqual(3);
    expect(dotContrast("#b98a00", WHITE, INK)).toBeGreaterThanOrEqual(3);
  });

  it("flips for a dark theme the same way", () => {
    // On a dark ground the lightest is the text; a light shade flips to the ground.
    expect(dotColor("#e8c547", "#ededef", "#0b0b0c")).toBe("#0b0b0c");
    expect(dotColor("#3366cc", "#ededef", "#0b0b0c")).toBe("#ededef");
  });
});

describe("the tones of a non-sigil face", () => {
  it("is the shade, its tints and shades, then the lightest", () => {
    const ramp = toneRamp("#3366cc", { ground: WHITE, text: INK });
    expect(ramp).toHaveLength(5);
    expect(ramp[0]).toBe("#3366cc");
    expect(ramp[4]).toBe(WHITE);
    expect(ramp[1]).toBe(mixHex("#3366cc", WHITE, 0.45));
    expect(ramp[2]).toBe(mixHex("#3366cc", INK, 0.4));
  });

  it("is a ramp of greys from the text for a plain face", () => {
    const ramp = toneRamp(null, { ground: WHITE, text: INK });
    expect(ramp[0]).toBe(INK);
    expect(contrastRatio(ramp[4], WHITE)).toBeLessThan(1.2);
  });
});

describe("a plain sigil", () => {
  it("is black on white or white on black, whatever the theme tints its text and ground", () => {
    expect(plainSigil({ ground: "#fdf6e3", text: "#586e75" })).toEqual({ ground: WHITE, dots: INK });
    expect(plainSigil({ ground: "#1e1e2e", text: "#cdd6f4" })).toEqual({ ground: "#0b0b0c", dots: "#ededef" });
  });
});

describe("a profile's defaults", () => {
  it("is a plain sigil drawn from the agent id", () => {
    expect(resolveProfile(undefined, "nancy")).toEqual({ style: "sigil", color: "plain", seed: "nancy" });
    expect(resolveProfile({ color: "blue" }, "nancy")).toEqual({ style: "sigil", color: "blue", seed: "nancy" });
    expect(resolveProfile({ style: "ring", seed: "k3f9zq" }, "nancy")).toEqual({ style: "ring", color: "plain", seed: "k3f9zq" });
  });
});

describe("the random parts", () => {
  it("rerolls to a new seed every time", () => {
    let seed = newSeed();
    for (let i = 0; i < 50; i++) {
      const next = newSeed(seed);
      expect(next).not.toBe(seed);
      expect(next.length).toBeGreaterThanOrEqual(4);
      seed = next;
    }
  });

  it("starts a new agent on one of the eight slots", () => {
    for (let i = 0; i < 50; i++) expect(AGENT_SLOTS).toContain(randomSlot());
  });
});
