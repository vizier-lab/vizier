import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, userEvent } from "storybook/test";
import { EffortControl, type EffortLevel } from "./EffortControl";

const names = { off: "Off", on: "On", minimal: "Minimal", low: "Low", medium: "Medium", high: "High", xhigh: "XHigh", max: "Max" };
const levels = (...values: (keyof typeof names)[]): EffortLevel[] => values.map((value) => ({ value, label: names[value] }));
const five = levels("low", "medium", "high", "xhigh", "max");

const meta = {
  title: "Components/Actions & inputs/EffortControl",
  component: EffortControl,
  tags: ["approved"],
  parameters: {
    vizier: { id: "X131", replaces: null },
    docs: {
      description: {
        component:
          "How hard the model thinks, at the foot of the model picker. The level's name, a thin slider with one dot per level, and Reset when something was changed. Arrow keys move one level.",
      },
    },
  },
  args: { levels: five, onChange: () => {} },
  decorators: [(Story) => <div className="w-340 max-w-full rounded-xl border border-border-strong bg-surface px-14">{Story()}</div>],
  render: function Render(args) {
    const [value, setValue] = useState(args.value);
    const [changed, setChanged] = useState(!!args.onReset);
    return (
      <EffortControl
        {...args}
        value={value}
        onChange={(v) => {
          setValue(v);
          setChanged(true);
        }}
        onReset={changed ? () => (setValue(undefined), setChanged(false)) : undefined}
      />
    );
  },
} satisfies Meta<typeof EffortControl>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Nothing chosen: the model decides, and there is no handle until a level is picked. */
export const ModelDefault: Story = {
  play: async ({ canvas }) => {
    const slider = canvas.getByRole("slider", { name: "Thinking effort" });
    await expect(slider).toHaveAttribute("aria-valuetext", "Default");
    slider.focus();
    await userEvent.keyboard("{Home}");
    await expect(slider).toHaveAttribute("aria-valuetext", "Low");
    await userEvent.click(canvas.getByRole("button", { name: "Reset" }));
    await expect(slider).toHaveAttribute("aria-valuetext", "Default");
  },
};

export const Chosen: Story = { args: { value: "high", onReset: () => {} } };

/** The most levels a model has. */
export const SevenLevels: Story = {
  args: { levels: levels("off", "minimal", "low", "medium", "high", "xhigh", "max"), value: "xhigh", onReset: () => {} },
};

export const OnOrOff: Story = { args: { levels: levels("off", "on"), value: "on", onReset: () => {} } };

/** The chosen level isn't on this model, so the nearest one is used. */
export const Replaced: Story = {
  args: { levels: levels("low", "medium", "high"), value: "high", onReset: () => {}, note: "Max isn’t on this model, so it uses High." },
};

export const NotOnThisModel: Story = { args: { levels: [] } };
