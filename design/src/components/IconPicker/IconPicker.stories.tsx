import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import type { IconName } from "../../icons/map";
import { IconPicker } from "./IconPicker";

const ICONS: IconName[] = [
  "square-check", "list-checks", "list", "table", "calendar", "clock", "activity", "chart-column",
  "chart-line", "pie-chart", "gauge", "calculator", "percent", "coins", "piggy-bank", "wallet",
  "receipt", "ticket", "credit-card", "shopping-cart", "package", "truck", "gift", "briefcase",
  "dumbbell", "heart-pulse", "utensils", "sprout", "book", "graduation-cap", "notebook-pen", "file",
  "folder", "lightbulb", "music", "languages", "image", "newspaper", "plane", "database",
];

const meta = {
  title: "Components/Apps/IconPicker",
  component: IconPicker,
  tags: ["approved"],
  parameters: { vizier: { id: "A3", replaces: null } },
  args: { "aria-label": "Icon", icons: ICONS, value: "square-check", letter: "H", onChange: () => {} },
  render: function Render(args) {
    const [value, setValue] = useState(args.value);
    return <IconPicker {...args} value={value} onChange={setValue} className="max-w-392" />;
  },
} satisfies Meta<typeof IconPicker>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Chosen: Story = {};

/** No icon: the tile shows the name's first letter. */
export const FirstLetter: Story = { args: { value: null } };
