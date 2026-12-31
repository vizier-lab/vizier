import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { SigilProfilesProvider } from "../../lib/SigilProfiles";
import { AgentName } from "./AgentName";

const draw = (profiles: Record<string, { color?: "blue" | "plain" } | undefined>) =>
  renderToStaticMarkup(createElement(SigilProfilesProvider, { profiles, children: createElement(AgentName, { agentId: "ledger", className: "nm" }, "Ledger") }));

describe("an agent's name", () => {
  it("is just the name when the agent has no color", () => {
    expect(draw({})).toBe('<span data-agent="ledger" class="nm">Ledger</span>');
    expect(draw({ ledger: { color: "plain" } })).toBe('<span data-agent="ledger" class="nm">Ledger</span>');
  });

  it("falls back to the id", () => {
    expect(renderToStaticMarkup(createElement(AgentName, { agentId: "ledger" }))).toBe('<span data-agent="ledger">ledger</span>');
  });

  // Without a stylesheet there are no theme colors to read (this runs in node), so a colored agent
  // is drawn plain rather than with a guessed shade. The browser story checks the colored case.
  it("is plain when the page has no theme colors to read", () => {
    expect(draw({ ledger: { color: "blue" } })).toBe('<span data-agent="ledger" class="nm">Ledger</span>');
  });
});
