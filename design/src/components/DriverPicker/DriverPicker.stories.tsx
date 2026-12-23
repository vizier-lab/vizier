import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, within } from "storybook/test";
import { Sigil } from "../../brand/Sigil/Sigil";
import { DriverPicker, type DriverChoice } from "./DriverPicker";

const choice = (id: string, name: string, current = false): DriverChoice => ({
  id,
  name,
  sigil: <Sigil size="xs" agentId={id} />,
  current,
});

const meta = {
  title: "Components/Apps/DriverPicker",
  component: DriverPicker,
  tags: ["approved"],
  parameters: { vizier: { id: "A4", replaces: null } },
  args: {
    choices: [choice("archivist", "Archivist", true), choice("scout", "Scout")],
    onUse: fn(),
    className: "w-344 rounded-lg border border-border-strong bg-surface",
  },
} satisfies Meta<typeof DriverPicker>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Another agent switches at once; the current one does nothing. */
export const Choosing: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    await userEvent.click(canvas.getByRole("button", { name: /Archivist/ }));
    await expect(args.onUse).not.toHaveBeenCalled();
    await userEvent.click(canvas.getByRole("button", { name: /Scout/ }));
    await expect(args.onUse).toHaveBeenCalledWith("scout");
  },
};
