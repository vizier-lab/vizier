import type { Meta, StoryObj } from "@storybook/react-vite";
import { HandoverSummary } from "../HandoverSummary";
import { WorkDivider } from "./WorkDivider";

const meta = {
  title: "Components/Chat/WorkDivider",
  component: WorkDivider,
  parameters: { vizier: { id: "X138", replaces: null } },
  args: { agentId: "scout", label: "Worked on this", meta: "10:42" },
  decorators: [(Story) => <div className="w-640">{Story()}</div>],
} satisfies Meta<typeof WorkDivider>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** A long label truncates and the lines stay. */
export const Scheduled: Story = { args: { label: "Scheduled: every Monday and Thursday at nine in the morning, Asia/Jakarta time" } };

export const Open: Story = {
  args: { open: true },
  render: (args) => (
    <div className="flex flex-col gap-8">
      <WorkDivider {...args} />
      <HandoverSummary heading="Instruction">Gather this week's sales and compare them with last week's.</HandoverSummary>
    </div>
  ),
};
