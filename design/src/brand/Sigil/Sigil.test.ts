import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { SigilProfilesProvider } from "../../lib/SigilProfiles";
import { Sigil } from "./Sigil";
import { sigilCells } from "./sigilCells";

const draw = (props: Parameters<typeof Sigil>[0]) => renderToStaticMarkup(createElement(Sigil, props));

describe("an agent with no profile", () => {
  it("draws the plain sigil it always did: dots in the text color on the ground, one dot per lit cell", () => {
    const html = draw({ agentId: "research" });
    expect(html).toContain("border-border-strong bg-ground");
    expect(html).not.toContain("background-color");
    expect(html.match(/<circle/g)?.length).toBe(sigilCells("research").filter(Boolean).length);
    expect(html).toContain("fill-fg");
    // Ink is the accent in a colored theme, which would tint a plain face.
    expect(html).not.toContain("fill-ink");
  });

  it("is the same when the surrounding provider has nothing for it", () => {
    const bare = draw({ agentId: "research" });
    const provided = renderToStaticMarkup(
      createElement(SigilProfilesProvider, { profiles: new Map(), children: createElement(Sigil, { agentId: "research" }) }),
    );
    expect(provided).toBe(bare);
  });

  it("marks the live dot", () => {
    expect(draw({ agentId: "research", live: true })).toContain("fill-live");
  });
});

describe("a seed", () => {
  it("replaces the agent id as the pattern's source", () => {
    const withSeed = draw({ agentId: "research", profile: { seed: "k3f9zq" } });
    expect(withSeed.match(/<circle/g)?.length).toBe(sigilCells("k3f9zq").filter(Boolean).length);
    expect(withSeed).not.toBe(draw({ agentId: "research" }));
  });

  it("is read from the provider when the call site passes only an id", () => {
    const html = renderToStaticMarkup(
      createElement(SigilProfilesProvider, {
        profiles: { research: { seed: "k3f9zq" } },
        children: createElement(Sigil, { agentId: "research" }),
      }),
    );
    expect(html).toBe(draw({ agentId: "research", profile: { seed: "k3f9zq" } }));
  });
});

describe("every style", () => {
  for (const style of ["sigil", "bauhaus", "ring", "pixel"] as const) {
    it(`${style} is drawn from the seed: two seeds, two faces; the same seed, the same face`, () => {
      const face = (seed: string) => draw({ agentId: "research", profile: { style, color: "green", seed } });
      expect(face("k3f9zq")).not.toBe(face("m7b2xw"));
      expect(face("k3f9zq")).toBe(face("k3f9zq"));
    });

    it(`${style} ignores the agent id once there is a seed`, () => {
      // Only the mark that says whose face it is differs.
      const face = (agentId: string) => draw({ agentId, profile: { style, color: "green", seed: "k3f9zq" } }).replace(`data-agent="${agentId}"`, "");
      expect(face("research")).toBe(face("ledger"));
    });
  }
});

describe("a picture", () => {
  it("is drawn in place of the pattern, whatever the profile says", () => {
    const html = draw({ agentId: "research", image: "/p.png", profile: { color: "blue", style: "ring" } });
    expect(html).toContain('src="/p.png"');
    expect(html).not.toContain("<circle");
  });
});
