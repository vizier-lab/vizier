import type { Meta, StoryObj } from "@storybook/react-vite";
import { AppRow } from "./AppRow";

const meta = {
  title: "Components/Apps/AppRow",
  component: AppRow,
  tags: ["approved"],
  parameters: { vizier: { id: "A6", replaces: null } },
  args: { name: "Habits", icon: "square-check", detail: "app · Archivist", href: "#habits" },
  render: (args) => <AppRow {...args} className="max-w-375" />,
} satisfies Meta<typeof AppRow>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Driven: Story = {};
export const Counting: Story = { args: { name: "PR board", icon: null, count: 3, detail: "app · Scout" } };
export const NoDriver: Story = { args: { name: "Budget", icon: null, detail: "no driver", noDriver: true } };
export const Draft: Story = { args: { name: "Untitled app", icon: null, detail: "draft" } };
