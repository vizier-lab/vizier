import { describe, expect, it } from "vitest";
import { sigilCells } from "./sigilCells";

const rows = (cells: boolean[]) =>
  Array.from({ length: 8 }, (_, r) => cells.slice(r * 8, r * 8 + 8).map((lit) => (lit ? "#" : ".")).join("")).join("/");

// Choosing a color or a style never moves an agent's pattern, so these are the pins that fail if
// the rule, or the seed an agent without a profile uses, ever changes.
describe("the sigil rule", () => {
  it.each([
    ["research", "..####../..####../.######./..####../##.##.##/#.####.#/.#....#./.##..##."],
    ["nancy", ".##..##./..####../#.####.#/########/.##..##./#.####.#/#.#..#.#/#.#..#.#"],
    ["shen", "#.####.#/#......#/..####../#.####.#/########/#.#..#.#/.#....#./.#.##.#."],
    ["ledger", "..####../...##.../..####../#......#/..####../###..###/.######./.######."],
    // The first hash lights 46 cells, over the limit, so this is the one drawn from "agent-89#".
    ["agent-89", "########/..#..#../......../...##.../#.####.#/##.##.##/#.#..#.#/.######."],
  ])("draws %s as before", (id, expected) => {
    expect(rows(sigilCells(id))).toBe(expected);
  });

  it("is mirrored and the same every time", () => {
    const cells = sigilCells("research");
    for (let r = 0; r < 8; r++) for (let c = 0; c < 4; c++) expect(cells[r * 8 + c]).toBe(cells[r * 8 + 7 - c]);
    expect(sigilCells("research")).toEqual(cells);
  });
});
