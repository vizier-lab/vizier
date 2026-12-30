import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, fn, waitFor } from "storybook/test";
import { SigilProfilesProvider } from "../../lib/SigilProfiles";
import { AgentPortrait } from "../AgentPortrait/AgentPortrait";
import { Button } from "../Button/Button";
import { AgentFileCard, HELD_SCALE } from "./AgentFileCard";

const PORTRAIT = <AgentPortrait agentId="herald" name="Herald" description="Reads the news before you do." model="anthropic/claude-opus-5-6" />;

const meta = {
  title: "Components/Agents & dreams/AgentFileCard",
  component: AgentFileCard,
  parameters: { vizier: { id: "X147", replaces: null } },
  args: { state: "reading", portrait: PORTRAIT },
  decorators: [
    (Story) => (
      <SigilProfilesProvider profiles={{ herald: { style: "bauhaus", color: "orange" } }}>
        <Story />
      </SigilProfilesProvider>
    ),
  ],
} satisfies Meta<typeof AgentFileCard>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Beside the pointer while a file is dragged: smaller, with its words at their usual size. */
export const Held: Story = {
  args: { state: "held", label: "Drop to import", hint: "A .vz or Vizierfile", at: { x: 0.5, y: 0.4 } },
  render: (args) => <AgentFileCard {...args} style={{ transform: `scale(${HELD_SCALE})`, transformOrigin: "top left" }} />,
};

/** Rings run out from the mark while the file is sent and checked. */
export const Reading: Story = {};

export const Failed: Story = { args: { state: "failed" } };

export const Read: Story = { args: { state: "read" } };

/** The face comes through the mark's dots first, then the field's, until they join. */
export const Arriving: Story = {
  args: { state: "read", arriving: true, onArrived: fn() },
  render: (args) => {
    const [run, setRun] = useState(0);
    return (
      <div className="flex flex-col items-start gap-16">
        <AgentFileCard key={run} {...args} />
        <Button onClick={() => setRun(run + 1)}>Again</Button>
      </div>
    );
  },
  play: async ({ args }) => {
    await waitFor(() => expect(args.onArrived).toHaveBeenCalled(), { timeout: 3000 });
  },
};
