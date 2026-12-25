import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, within } from "storybook/test";
import { StepBar } from "./StepBar";

const meta = {
  title: "Components/Layout/StepBar",
  component: StepBar,
  parameters: {
    vizier: { id: "X132", replaces: null },
    docs: { description: { component: "The foot of a page made of steps (Export, Import): what it leads to, Back and Continue. The last button does the work and the box shows how far it is." } },
  },
  args: { message: "aria.vz, about 88 MB", onBack: fn(), nextLabel: "Continue", onNext: fn() },
} satisfies Meta<typeof StepBar>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {
  play: async ({ canvasElement, args }) => {
    await userEvent.click(within(canvasElement).getByRole("button", { name: "Continue" }));
    await expect(args.onNext).toHaveBeenCalled();
  },
};

export const Last: Story = { args: { message: "Saves aria.vz, about 88 MB", nextLabel: "Export", nextIcon: "download" } };

export const Working: Story = { args: { progress: { label: "Sending the file, 42%", value: 42 }, nextLabel: "Create agent", busy: true, backDisabled: true } };

/** How far it is can't be known. */
export const Unmeasured: Story = { args: { progress: { label: "Packing aria.vz…", value: null }, nextLabel: "Export", busy: true, backDisabled: true } };

export const Refused: Story = { args: { error: "Weekly review was deleted and is no longer included. Look it over and export again.", nextLabel: "Export", nextIcon: "download" } };
