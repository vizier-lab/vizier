// lint-tokens-exempt: the colors are part of the faces under test.
import { createHash } from "node:crypto";
import { afterEach, describe, expect, it, vi } from "vitest";
import { defaultLook, drawFace, FACE_PARTS, isOptional, lookOf, shuffledLook, type FacePart, type Look } from "./face";

const IDS = ["bayu", "sari", "tom", "ines", "0b9d1a7e-5f0e-4f0e-9a51-0e6f3a1c2d3e", "4c1f7e02-8a3d-4b6e-b1d2-7f9e0a5c6b8d", "ken", "putri", "", "é👩‍💻"];
const short = (look: Look) => (Object.keys(FACE_PARTS) as FacePart[]).map((part) => look[part] ?? "-").join(" ");
const print = (text: string) => createHash("sha256").update(text).digest("hex").slice(0, 16);

afterEach(() => vi.restoreAllMocks());

describe("the face nobody chose", () => {
  it("never changes for the same account", () => {
    expect(Object.fromEntries(IDS.map((id) => [id, short(defaultLook(id))]))).toMatchSnapshot();
  });

  it("is calm: no frown, closed eye or beard", () => {
    for (let i = 0; i < 2000; i++) {
      const look = defaultLook(`account-${i}`);
      expect(look.mouth.startsWith("happy")).toBe(true);
      expect(look.beard).toBeNull();
      expect(["variant01", "variant18", "variant22"]).not.toContain(look.eyes);
    }
  });
});

describe("drawing", () => {
  it("draws the same picture for the same face", () => {
    const pictures = IDS.slice(0, 5).map((id, i) => print(drawFace(defaultLook(id), { wide: i % 2 === 1 })));
    expect(pictures).toMatchSnapshot();
  });

  it("is a picture of its own and asks nobody for it", () => {
    const fetched = vi.spyOn(globalThis, "fetch");
    const uri = drawFace({ ...defaultLook("bayu"), ground: "#c4dbee", hair_color: "#33558f", hair_accessories: "flowers" });
    expect(uri.startsWith("data:image/svg+xml")).toBe(true);
    expect(decodeURIComponent(uri)).toContain("#33558f");
    expect(fetched).not.toHaveBeenCalled();
  });

  it("draws every part, and each differently", () => {
    const base = defaultLook("bayu");
    for (const part of Object.keys(FACE_PARTS) as FacePart[]) {
      const pictures = new Set(FACE_PARTS[part].map((value) => drawFace({ ...base, [part]: value })));
      if (isOptional(part)) pictures.add(drawFace({ ...base, [part]: null }));
      expect(pictures.size, part).toBe(FACE_PARTS[part].length + (isOptional(part) ? 1 : 0));
    }
  });
});

describe("a saved face", () => {
  it("takes the account's own part for one it doesn't know", () => {
    const own = defaultLook("bayu");
    const saved = { ...own, hair: "variant99", glasses: "monocle01", eyes: "variant02" };
    expect(lookOf("bayu", saved)).toEqual({ ...own, glasses: null, eyes: "variant02" });
    expect(lookOf("bayu")).toEqual(own);
  });

  it("keeps its colors when shuffled", () => {
    const look = { ...defaultLook("bayu"), ground: "#c4dbee", skin: "#b57e50" };
    const next = shuffledLook(look);
    expect([next.ground, next.hair_color, next.skin]).toEqual(["#c4dbee", look.hair_color, "#b57e50"]);
  });
});
