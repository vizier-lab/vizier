import type { Meta, StoryObj } from "@storybook/react-vite";
import { SettingsCard } from "./SettingsCard";

const meta = {
  title: "Components/Projects/SettingsCard",
  component: SettingsCard,
  parameters: { vizier: { id: "D85", replaces: null } },
  args: {
    title: ".vizier/settings.json changed",
    changes: ["Allows shell:cargo * without asking"],
    children: "The old rules hold until you accept. A command you allow can still write outside the folder.",
    onReview: () => {},
    onAccept: () => {},
  },
  decorators: [(Story) => <div className="w-640">{Story()}</div>],
} satisfies Meta<typeof SettingsCard>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** The file can't be read, so there is nothing to accept. */
export const Invalid: Story = {
  args: { title: ".vizier/settings.json can’t be used", changes: ["Line 4: expected a comma"], children: "The project runs as cautious until it is fixed.", onAccept: undefined },
};

export const Missing: Story = {
  args: { title: "This project has no settings", changes: [], children: "It runs as cautious: edits and commands ask first.", onReview: undefined, acceptLabel: "Create with balanced" },
};
