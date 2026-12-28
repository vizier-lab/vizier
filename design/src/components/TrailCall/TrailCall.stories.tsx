import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect } from "storybook/test";
import { SigilProfilesProvider } from "../../lib/SigilProfiles";
import { CallGlyphIcon } from "../CallIcons/CallIcons";
import { ScriptCall } from "../ScriptCall/ScriptCall";
import { TrailCall } from "./TrailCall";

const meta = {
  title: "Components/Chat/TrailCall",
  component: TrailCall,
  tags: ["approved"],
  parameters: { vizier: { id: "D51", replaces: null } },
  args: { name: "execute_python", intent: "compare benchmark notes, render table", duration: "12.6s", state: "done" },
  argTypes: { state: { control: "inline-radio", options: ["done", "running", "failed", "limit", "lookup"] } },
  decorators: [(Story) => <ul className="w-480 rounded-lg bg-surface p-12">{Story()}</ul>],
} satisfies Meta<typeof TrailCall>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Done: Story = {};

export const Running: Story = { args: { state: "running" } };

export const Failed: Story = { args: { state: "failed", duration: "0.6s" } };

export const Limit: Story = { args: { state: "limit", intent: "re-run p99 on all 2.1M passages", duration: "30.0s" } };

/** A lookup: quieter, no time. */
export const Lookup: Story = { args: { state: "lookup", name: "list_tool_functions", intent: "memory · 8 functions" } };

const memory = <CallGlyphIcon glyph={{ icon: "memory" }} size={13} />;
const web = <CallGlyphIcon glyph={{ icon: "globe" }} size={13} />;
const github = <CallGlyphIcon glyph={{ brand: "github" }} size={13} />;

/** In plain words: the run's intent as the row, marked by what it used most; +N for the rest. */
export const Plain: Story = {
  args: {
    name: undefined,
    intent: undefined,
    label: "Find the latest release notes online",
    icon: web,
    more: 1,
    duration: "2.4s",
  },
};

/** No intent was stated: a sentence made from what it used. */
export const PlainNoIntent: Story = {
  args: { ...Plain.args, label: "Searched the web and memory" },
};

/** Failed: the marker and time are red. */
export const PlainFailed: Story = {
  args: { ...Plain.args, label: "Look up open issues for the 0.9 milestone", icon: github, state: "failed", duration: "1.6s" },
};

/** A trail of plain rows: the times line up whatever each row used. */
export const PlainTrail: Story = {
  render: () => (
    <>
      <TrailCall label="Check what we discussed last week" icon={memory} duration="0.8s">
        <ScriptCall name="memory_search" icon={memory} args='"last week"' duration="0.3s" />
      </TrailCall>
      <TrailCall label="Find the latest release notes online" icon={web} more={1} duration="2.4s" />
      {/* A script that called no tool: the code icon. */}
      <TrailCall label="Work out how long until the launch" icon={<CallGlyphIcon glyph={{ icon: "code" }} size={13} />} duration="0.1s" />
      <TrailCall label="Look up open issues for the 0.9 milestone" icon={github} duration="1.6s" />
      <TrailCall label="Draft the weekly summary" state="running" icon={memory} />
    </>
  ),
};

/** Running, the icon takes the agent's color and the word beside it is grey. */
export const RunningInAgentColor: Story = {
  args: { ...Plain.args, state: "running", agentId: "ledger" },
  decorators: [(Story) => <SigilProfilesProvider profiles={{ ledger: { color: "blue" } }}>{Story()}</SigilProfilesProvider>],
  play: async ({ canvasElement }) => {
    const marks = [...canvasElement.querySelectorAll<HTMLElement>("[aria-hidden].text-live-text")];
    expect(marks.length).toBeGreaterThan(0);
    for (const mark of marks) expect(mark.style.color).not.toBe("");
  },
};
