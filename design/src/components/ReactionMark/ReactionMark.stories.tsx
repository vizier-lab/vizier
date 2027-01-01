import type { Meta, StoryObj } from "@storybook/react-vite";
import { ReactionMark } from "./ReactionMark";

const meta = {
  title: "Components/Chat/ReactionMark",
  component: ReactionMark,
  tags: ["approved"],
  parameters: { vizier: { id: "X148" } },
  args: { emoji: "👍", who: "Aria" },
} satisfies Meta<typeof ReactionMark>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};
