import type { Meta, StoryObj } from "@storybook/react-vite";
import { ProjectFacts } from "./ProjectFacts";

const none = () => {};

const meta = {
  title: "Components/Projects/ProjectFacts",
  component: ProjectFacts,
  parameters: { vizier: { id: "D95", replaces: null } },
  args: {
    facts: [
      { key: "preset", label: "balanced", title: "Allowed here: balanced", onSelect: none },
      { key: "AGENTS.md", label: "AGENTS.md", title: "Instructions: AGENTS.md", onSelect: none },
    ],
  },
  decorators: [(Story) => <div className="w-340 bg-panel p-20">{Story()}</div>],
} satisfies Meta<typeof ProjectFacts>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** The settings changed, or can't be used: the person is asked about it. */
export const Waiting: Story = { args: { facts: [{ key: "preset", label: "cautious", warn: true, onSelect: none }] } };
