import type { Meta, StoryObj } from "@storybook/react-vite";
import { ReplyCallout } from "./ReplyCallout";

const meta = {
  title: "Components/Rich text/ReplyCallout",
  component: ReplyCallout,
  tags: ["approved"],
  parameters: { vizier: { id: "X140", replaces: null } },
  args: { kind: "warning", children: <p>Writes stop for about two minutes.</p> },
  argTypes: { kind: { control: "select", options: ["note", "tip", "important", "warning", "caution"] } },
  decorators: [(Story) => <div className="w-480 max-w-full">{Story()}</div>],
} satisfies Meta<typeof ReplyCallout>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

export const Kinds: Story = {
  render: () => (
    <div className="flex flex-col gap-12">
      <ReplyCallout kind="note"><p>Old links keep working.</p></ReplyCallout>
      <ReplyCallout kind="tip"><p>Run it at night.</p></ReplyCallout>
      <ReplyCallout kind="important"><p>Every agent needs the new address.</p></ReplyCallout>
      <ReplyCallout kind="warning"><p>Writes stop for about two minutes.</p></ReplyCallout>
      <ReplyCallout kind="caution"><p>Deleting the old index can’t be undone.</p></ReplyCallout>
    </div>
  ),
};
