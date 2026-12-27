import { describe, expect, it } from "vitest";
import { markdownMarks } from "./markdownMarks";

/** The words of each look, so a test reads as the message does. */
const read = (text: string) => {
  const lines = text.split("\n");
  return markdownMarks(lines).flatMap((l, i) => l.spans.filter((s) => s.look !== "mark").map((s) => `${s.look}:${lines[i].slice(s.from, s.to)}`));
};
const looks = (text: string) => markdownMarks(text.split("\n")).map((l) => [l.look, l.first && "first", l.last && "last"].filter(Boolean).join(" "));

describe("markdownMarks", () => {
  it("finds emphasis and leaves the marks out of the words", () => {
    expect(read("a **b** _c_ *d* ~~e~~")).toEqual(["strong:b", "em:c", "em:d", "strike:e"]);
    expect(markdownMarks(["**b**"])[0].spans.filter((s) => s.look === "mark")).toEqual([
      { from: 0, to: 2, look: "mark" },
      { from: 3, to: 5, look: "mark" },
    ]);
  });

  it("reads emphasis inside emphasis", () => {
    expect(read("***a***").sort()).toEqual(["em:**a**", "strong:a"]);
    expect(read("**a _b_ c**").sort()).toEqual(["em:b", "strong:a _b_ c"]);
    expect(read("**a*b**")).toEqual(["strong:a*b"]);
  });

  it("leaves alone what only looks like a mark", () => {
    for (const text of ["2 * 3 * 4", "my_file_name", "src/*.ts and", "**open", "\\*a\\*", "#tag", "https://x.io/a_b_c", "[[memory:_a_]]", "-5"]) expect(read(text), text).toEqual([]);
    expect(looks("#tag\n-5")).toEqual(["", ""]);
  });

  it("reads nothing inside code", () => {
    expect(read("`a **b**` c")).toEqual(["code:a **b**"]);
    expect(read("``a ` b``")).toEqual(["code:a ` b"]);
    expect(read("```\n**a**\n```")).toEqual([]);
  });

  it("styles a link's words and not its address", () => {
    expect(read("[the **docs**](https://x.io/_a_)").sort()).toEqual(["link:the **docs**", "strong:docs"]);
  });

  it("knows the lines", () => {
    expect(looks("## a\n- b\n2. c\n> d\n---\ne")).toEqual(["heading", "list", "list", "quote", "", ""]);
    expect(looks("```sh\na\n\n```\nb")).toEqual(["fence first", "fence", "fence", "fence last", ""]);
    expect(looks("~~~\n```\n~~~")).toEqual(["fence first", "fence", "fence last"]);
    expect(looks("a\n```")).toEqual(["", "fence first last"]);
  });

  it("stays quick on what is hard to read", () => {
    const at = performance.now();
    for (const hard of ["*a ", "a* ", "`".repeat(3) + " ` ", "[", "**a*"]) markdownMarks(Array(15).fill(hard.repeat(3999 / hard.length)));
    markdownMarks([`${"x".repeat(200_000)}**a**`]);
    expect(performance.now() - at).toBeLessThan(2000);
  });
});
