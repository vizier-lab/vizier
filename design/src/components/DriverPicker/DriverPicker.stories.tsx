import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, fn, userEvent, within } from "storybook/test";
import { Sigil } from "../../brand/Sigil/Sigil";
import { DriverPicker, type DriverChoice } from "./DriverPicker";

const choice = (id: string, name: string, more: Partial<DriverChoice> = {}): DriverChoice => ({
  id,
  name,
  sigil: <Sigil size="xs" agentId={id} />,
  current: false,
  missing: [],
  met: ["time", "mcp: google-cal", "secret: CAL_TOKEN"],
  functionsOff: 0,
  ...more,
});

const CHOICES: DriverChoice[] = [
  choice("archivist", "Archivist", { current: true }),
  choice("scout", "Scout"),
  choice("quill", "Quill", {
    missing: ["google-cal server not set up", "secret CAL_TOKEN not set"],
    met: ["time"],
    functionsOff: 2,
  }),
  choice("ledger", "Ledger", { missing: ["secret CAL_TOKEN not set"], met: ["time", "mcp: google-cal"], functionsOff: 1 }),
];

const meta = {
  title: "Components/Apps/DriverPicker",
  component: DriverPicker,
  tags: ["approved"],
  parameters: { vizier: { id: "A4", replaces: null } },
  args: {
    appName: "Habits",
    needs: ["time", "mcp: google-cal", "secret: CAL_TOKEN"],
    choices: CHOICES,
    expanded: null,
    onExpand: fn(),
    onUse: fn(),
    onSetUp: fn(),
  },
  render: function Render(args) {
    const [expanded, setExpanded] = useState(args.expanded);
    return (
      <DriverPicker
        {...args}
        expanded={expanded}
        onExpand={(id) => {
          setExpanded(id);
          args.onExpand(id);
        }}
        className="w-344 rounded-lg border border-border-strong bg-surface"
      />
    );
  },
} satisfies Meta<typeof DriverPicker>;

export default meta;
type Story = StoryObj<typeof meta>;

/** A ready agent switches at once; the current one does nothing. */
export const Ready: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    await userEvent.click(canvas.getByRole("button", { name: /Archivist/ }));
    await expect(args.onUse).not.toHaveBeenCalled();
    await userEvent.click(canvas.getByRole("button", { name: /Scout/ }));
    await expect(args.onUse).toHaveBeenCalledWith("scout");
  },
};

/** One that lacks something opens what it lacks before it can be used. */
export const Missing: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    await userEvent.click(canvas.getByRole("button", { name: /Quill/ }));
    await expect(args.onUse).not.toHaveBeenCalled();
    await expect(canvas.getByText("secret CAL_TOKEN not set")).toBeVisible();
    await userEvent.click(canvas.getByRole("button", { name: "Set up on Quill →" }));
    await expect(args.onSetUp).toHaveBeenCalledWith("quill");
    await userEvent.click(canvas.getByRole("button", { name: "Use Quill" }));
    await expect(args.onUse).toHaveBeenCalledWith("quill");
  },
};

export const Switching: Story = { args: { busy: "scout" } };

export const NeedsNothing: Story = {
  args: { needs: [], choices: [choice("archivist", "Archivist", { current: true, met: [] }), choice("scout", "Scout", { met: [] })] },
};
