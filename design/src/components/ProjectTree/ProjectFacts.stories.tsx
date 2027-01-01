import type { Meta, StoryObj } from "@storybook/react-vite";
import { PresetMenu } from "./PresetMenu";
import { PRESETS } from "./PresetMenu.stories";
import { ProjectFacts } from "./ProjectFacts";

const none = () => {};

const meta = {
  title: "Components/Projects/ProjectFacts",
  component: ProjectFacts,
  parameters: { vizier: { id: "D95", replaces: null } },
  args: {
    lead: <PresetMenu value="auto" options={PRESETS} onChoose={none} onOpenSettings={none} />,
    facts: [
      { key: "AGENTS.md", label: "AGENTS.md", title: "Instructions: AGENTS.md", onSelect: none },
    ],
  },
  decorators: [(Story) => <div className="w-340 bg-panel p-20">{Story()}</div>],
} satisfies Meta<typeof ProjectFacts>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** The settings changed, or can't be used: the person is asked about it. */
export const Waiting: Story = { args: { lead: <PresetMenu value="cautious" warn options={PRESETS} onChoose={none} onOpenSettings={none} /> } };
