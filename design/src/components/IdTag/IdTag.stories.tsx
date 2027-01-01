import type { Meta, StoryObj } from "@storybook/react-vite";
import { IdTag } from "./IdTag";

const meta = {
  title: "Components/Projects/IdTag",
  component: IdTag,
  parameters: { vizier: { id: "D89", replaces: null } },
  args: { children: "FR-001" },
} satisfies Meta<typeof IdTag>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Plain: Story = {};

/** Goes to the requirement in the spec. */
export const Link: Story = { args: { onClick: () => {} } };
