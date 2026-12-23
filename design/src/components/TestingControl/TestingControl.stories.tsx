import type { Meta, StoryObj } from "@storybook/react-vite";
import { TestingControl } from "./TestingControl";

const meta = {
  title: "Components/Layout/TestingControl",
  component: TestingControl,
  tags: ["needs-review"],
  parameters: { vizier: { id: "X129", replaces: null } },
  args: { label: "Testing v5", title: "Archivist is testing on a copy of your data. Nothing here is saved.", onStop: () => {} },
} satisfies Meta<typeof TestingControl>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

export const StagedChange: Story = { args: { label: "Testing a change" } };
