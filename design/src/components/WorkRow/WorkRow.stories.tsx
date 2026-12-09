import type { Meta, StoryObj } from "@storybook/react-vite";
import { Icon } from "../../icons/Icon";
import { WorkAsked, WorkFace, WorkRow } from "./WorkRow";

const meta = {
  title: "Components/Chat/WorkRow",
  tags: ["approved"],
  parameters: { vizier: { id: "059-A", replaces: "BackgroundWork and SubagentWorker cards" } },
  component: WorkRow,
  args: { words: "Re-index the ops runbooks" },
} satisfies Meta<typeof WorkRow>;

export default meta;
type Story = StoryObj<typeof meta>;

export const States: Story = {
  render: () => (
    <div className="flex w-480 max-w-full flex-col gap-2">
      <WorkRow live words="Re-index the ops runbooks" tools={<Icon name="briefcase" size={13} />} time="2:10" />
      <WorkRow still words="Build the timeline chart" status="not delivered yet" time="0:18" />
      <WorkRow words="Fetch the queue metrics" status="failed" failed time="0:09" />
      <WorkRow still face={<WorkFace>1</WorkFace>} words="Read the gateway logs" status="waiting for talos" time="1:12" />
      <WorkRow live face={<WorkFace>2</WorkFace>} words="Compare the retry settings with what the queue docs recommend" time="1:12" />
      <WorkRow live face={<WorkFace>A</WorkFace>} name="archivist" words="How long do we keep gateway logs?" time="1:05" />
    </div>
  ),
};

export const Asked: Story = {
  render: () => (
    <div className="flex w-480 max-w-full flex-col">
      <WorkAsked>List every webhook that retried more than five times between 02:14 and 02:51.</WorkAsked>
    </div>
  ),
};
