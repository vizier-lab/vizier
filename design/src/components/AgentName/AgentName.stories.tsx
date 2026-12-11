import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, within } from "storybook/test";
import { AGENT_SLOTS, COLOR_LABEL } from "../../lib/agentFace";
import { SigilProfilesProvider } from "../../lib/SigilProfiles";
import { AgentName } from "./AgentName";

const meta = {
  title: "Components/Agents & dreams/AgentName",
  component: AgentName,
  tags: ["approved"],
  parameters: {
    vizier: { id: "X98", replaces: null },
    docs: {
      description: {
        component:
          "An agent's own name, in its color, wherever a conversation says it: the chat header, above each reply, in the trail line, in a consultation, in banners. The color is the slot's shade in the viewer's theme, the same shade as the agent's face, so a name and its face always match. A plain agent's name keeps the color it is placed in. Names inside a message are content and are not colored.",
      },
    },
  },
  args: { agentId: "ledger", children: "Ledger" },
} satisfies Meta<typeof AgentName>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Plain: Story = { render: (args) => <AgentName {...args} className="type-body-strong text-fg" /> };

/** Every slot in the theme shown. Switch the theme and the mode and each takes that theme's shade. */
export const EverySlot: Story = {
  render: () => (
    <SigilProfilesProvider profiles={Object.fromEntries(AGENT_SLOTS.map((slot) => [slot, { color: slot }]))}>
      <ul className="flex flex-col gap-8">
        {AGENT_SLOTS.map((slot) => (
          <li key={slot} className="flex items-baseline gap-12">
            <AgentName agentId={slot} className="type-body-strong">
              {COLOR_LABEL[slot]}
            </AgentName>
            <span className="type-small text-muted">{COLOR_LABEL[slot]} agent</span>
          </li>
        ))}
      </ul>
    </SigilProfilesProvider>
  ),
  play: async ({ canvasElement }) => {
    const red = within(canvasElement).getAllByText("Red")[0];
    const blue = within(canvasElement).getAllByText("Blue")[0];
    expect(getComputedStyle(red).color).not.toBe(getComputedStyle(blue).color);
  },
};
