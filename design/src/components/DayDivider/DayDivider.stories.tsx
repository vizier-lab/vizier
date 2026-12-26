import type { Meta, StoryObj } from "@storybook/react-vite";
import { DayDivider } from "./DayDivider";

const meta = {
  title: "Components/Chat/DayDivider",
  component: DayDivider,
  tags: ["approved"],
  parameters: { vizier: { id: "D77", replaces: null } },
  args: { children: "Yesterday" },
} satisfies Meta<typeof DayDivider>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};
