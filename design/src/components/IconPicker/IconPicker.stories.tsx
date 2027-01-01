import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, userEvent, within } from "storybook/test";
import { IconPicker } from "./IconPicker";

const meta = {
  title: "Components/Apps/IconPicker",
  component: IconPicker,
  tags: ["approved"],
  parameters: { vizier: { id: "A3", replaces: null } },
  args: { "aria-label": "Icon", value: "square-check", letter: "H", onChange: () => {} },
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

/** Words beside an icon's name find it too. */
export const Searched: Story = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await userEvent.type(canvas.getByRole("searchbox"), "recipe");
    await expect(canvas.getByRole("radio", { name: "chef hat" })).toBeVisible();
    await expect(canvas.getAllByRole("radio")).toHaveLength(1);
  },
};

export const NothingFound: Story = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await userEvent.type(canvas.getByRole("searchbox"), "zzz");
    await expect(canvas.getByText(/No icon by that name/)).toBeVisible();
  },
};
