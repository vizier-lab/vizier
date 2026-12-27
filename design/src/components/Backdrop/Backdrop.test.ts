// lint-tokens-exempt: the checks need palettes of their own.
import { describe, expect, it } from "vitest";
import { contrast, parseHex, type Rgb } from "./color";
import { Life, LivingBoard } from "./life";
import { quieted, readColors, scenePalette, wordsOn, type BackdropColors } from "./palette";
import { covering, dragged } from "./picture";
import { toned, toneFor } from "./tone";

const theme = (panel: string, text: string, soft: string, faint: string, edge: string, unlit: string, hues: string[], charts: string[]): BackdropColors => ({
  panel: parseHex(panel),
  text: parseHex(text),
  soft: parseHex(soft),
  faint: parseHex(faint),
  edge: parseHex(edge),
  unlit: parseHex(unlit),
  hues: hues.map(parseHex),
  charts: charts.map(parseHex),
});
const grey = (hex: string) => Array(5).fill(hex) as string[];
const THEMES: Record<string, BackdropColors> = {
  light: theme("#ffffff", "#111114", "#3f3f46", "#6e6e78", "#a1a1aa", "#d4d4da", grey("#6e6e78"), ["#9b87f5", "#a8842f", "#e58fb4"]),
  dark: theme("#0b0b0c", "#ededef", "#d6d6dc", "#8b8b96", "#45454d", "#3a3a42", grey("#8b8b96"), ["#9b87f5", "#c9a45c", "#e58fb4"]),
  // Low contrast to begin with, and bright hues.
  latte: theme("#eff1f5", "#4c4f69", "#5e6179", "#6a6d82", "#b1b2d0", "#cfcfe2", ["#1e66f5", "#ee5c00", "#179299", "#c67a00", "#d461b6"], ["#db1963", "#a07013", "#439012"]),
};
const each = Object.entries(THEMES);

/** Repeatable noise in every color. */
const NOISE: Rgb[] = Array.from({ length: 400 }, (_, i) => [(i * 73) % 256, (i * 151) % 256, (i * 199) % 256]);
const NIGHT: Rgb[] = NOISE.map((c) => c.map((v) => v / 5) as Rgb);
const SNOW: Rgb[] = NOISE.map((c) => c.map((v) => 255 - v / 6) as Rgb);

describe("a background and the words on it", () => {
  it.each(each)("small words read on everything a scene draws (%s)", (_, colors) => {
    const words = wordsOn(colors);
    const { dot, hues, glows, sun } = scenePalette(colors);
    for (const color of [dot, ...hues, ...glows, sun]) expect(contrast(color, words)).toBeGreaterThanOrEqual(4.5);
  });

  it.each(each)("small words read on any picture (%s)", (_, colors) => {
    const words = wordsOn(colors);
    for (const picture of [NOISE, NIGHT, SNOW]) {
      const tone = toneFor(picture, colors);
      for (const c of picture) expect(contrast(toned(tone, c), words)).toBeGreaterThanOrEqual(4.5);
    }
  });

  it.each(each)("small words read on frames of an animation nobody sampled (%s)", (_, colors) => {
    const words = wordsOn(colors);
    const tone = toneFor(NIGHT, colors, true);
    for (const c of [...SNOW, [255, 255, 255] as Rgb, [0, 0, 0] as Rgb]) expect(contrast(toned(tone, c), words)).toBeGreaterThanOrEqual(4.5);
  });

  it("a picture keeps its hues", () => {
    const [r, , b] = toned(toneFor(NOISE, THEMES.dark), [230, 40, 40]);
    expect(r).toBeGreaterThan(b + 20);
  });

  it("a color that already reads is not weakened", () => {
    expect(quieted(THEMES.dark, parseHex("#141416")).map(Math.round)).toEqual(parseHex("#141416"));
  });

  it("scenes are grey in a theme with no palette", () => {
    const { hues, sun } = scenePalette(THEMES.light);
    expect(new Set([...hues, sun].map((c) => Math.max(...c) - Math.min(...c) < 12))).toEqual(new Set([true]));
  });

  it("nothing is drawn where the colors can't be read", () => {
    expect(readColors({ getPropertyValue: () => "" })).toBeNull();
  });
});

const alive = (life: Life) => {
  const out: string[] = [];
  for (let row = 0; row < life.rows; row++) for (let col = 0; col < life.cols; col++) if (life.cell(col, row) !== "dead") out.push(`${col},${row}`);
  return out.sort();
};

describe("Life", () => {
  it("a blinker turns, and turns back", () => {
    const life = new Life(40, 30);
    life.set([[10, 10], [11, 10], [12, 10]]);
    life.step();
    expect(alive(life)).toEqual(["11,10", "11,11", "11,9"]);
    expect(life.cell(11, 9)).toBe("born");
    expect(life.cell(11, 10)).toBe("old");
    life.step();
    expect(alive(life)).toEqual(["10,10", "11,10", "12,10"]);
  });

  it("a glider moves one down and one across in four steps", () => {
    const life = new Life(40, 30);
    const glider: [number, number][] = [[1, 0], [2, 1], [0, 2], [1, 2], [2, 2]];
    life.set(glider);
    for (let i = 0; i < 4; i++) life.step();
    expect(alive(life)).toEqual(glider.map(([x, y]) => `${x + 1},${y + 1}`).sort());
  });

  it("the gun fires a glider every 30 steps", () => {
    const life = new Life(48, 40);
    for (let i = 0; i < 60; i++) life.step();
    const before = alive(life).length;
    for (let i = 0; i < 30; i++) life.step();
    expect(alive(life).length).toBe(before + 5);
  });

  it("never settles, and never fills the page", () => {
    for (const [cols, rows] of [[112, 64], [34, 60]]) {
      const life = new Life(cols, rows);
      let same = 0;
      for (let i = 0; i < 2000; i++) {
        const before = life.generation % 60 ? "" : alive(life).join();
        life.live();
        if (before && before === alive(life).join()) same++;
        if (i % 100 === 0) expect(alive(life).length).toBeLessThan(cols * rows * 0.25);
      }
      expect(same).toBeLessThan(20);
      expect(alive(life).length).toBeGreaterThan(0);
    }
  });

  it("carries on from where it was after a long pause", () => {
    const board = new LivingBoard(48, 40, 0);
    const before = board.life.generation;
    board.at(3600);
    expect(board.life.generation - before).toBeLessThanOrEqual(30);
    board.at(3601);
    expect(board.life.generation - before).toBeLessThanOrEqual(36);
  });
});

describe("where a picture sits", () => {
  const box = { width: 200, height: 100 };
  it("covers the box, with the overflow shared by the position", () => {
    expect(covering(1000, 1000, box, { x: 0.5, y: 0 })).toEqual({ x: 0, y: 0, width: 1000, height: 500 });
    expect(covering(1000, 1000, box, { x: 0.5, y: 1 }).y).toBe(500);
  });
  it("follows the pointer, and stops at its edges", () => {
    expect(dragged({ width: 1000, height: 1000 }, box, { x: 0.5, y: 0.5 }, { x: 30, y: -50 })).toEqual({ x: 0.5, y: 1 });
    expect(dragged({ width: 1000, height: 1000 }, box, { x: 0.5, y: 0.5 }, { x: 0, y: 25 }).y).toBe(0.25);
  });
});
