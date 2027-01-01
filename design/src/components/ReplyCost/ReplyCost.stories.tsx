import type { Meta, StoryObj } from "@storybook/react-vite";
import { ReplyCost } from "./ReplyCost";

const text = {
  title: "Text",
  rows: [
    { label: "Input", amount: "100k", cost: "$0.008" },
    { label: "Cached input", amount: "6.3M", cost: "$0.024" },
    { label: "Output", amount: "34.1k", cost: "$0.010" },
  ],
};

const meta = {
  title: "Components/Chat/ReplyCost",
  component: ReplyCost,
  args: {
    label: "~$0.07",
    sections: [text, { title: "Image generation", rows: [{ label: "venice/seedream-v5-5-edit", amount: "×1", cost: "$0.030" }] }],
    total: { label: "Total", cost: "~$0.07" },
    note: "Took 1m 12s. Estimated from list prices.",
  },
  decorators: [(Story) => <div className="h-360 p-24">{Story()}</div>],
} satisfies Meta<typeof ReplyCost>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Point at the price, or press it to keep the breakdown open. */
export const WithImage: Story = {};

export const TextOnly: Story = { args: { label: "~$0.04", sections: [text], total: { label: "Total", cost: "~$0.04" } } };

export const UnpricedImage: Story = {
  args: {
    label: "~$0.04+",
    sections: [text, { title: "Image generation", rows: [{ label: "custom/painter", amount: "×1", cost: "unpriced" }] }],
    total: { label: "Total without unpriced", cost: "~$0.04" },
  },
};
