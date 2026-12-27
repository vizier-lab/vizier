import type { Meta, StoryObj } from "@storybook/react-vite";
import { DotGrid } from "./DotGrid";

const meta = {
  title: "Components/Feedback/DotGrid",
  component: DotGrid,
  tags: ["approved"],
  parameters: { vizier: { id: "X100", replaces: null } },
  args: { size: 32, label: "Loading" },
} satisfies Meta<typeof DotGrid>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Something is loading, with room for it. */
export const Ripple: Story = {};

/** The smallest it goes, the usual size, and a large empty place. */
export const Sizes: Story = {
  render: () => (
    <div className="flex items-end gap-24">
      <DotGrid size={22} />
      <DotGrid size={32} />
      <DotGrid size={64} />
    </div>
  ),
};

/** An agent being made: its face is not there yet. */
export const Flicker: Story = { args: { motion: "flicker", label: undefined } };
