import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, screen, userEvent, waitFor, within } from "storybook/test";
import { PresetMenu, type PresetOption } from "./PresetMenu";

export const PRESETS: PresetOption[] = [
  { id: "cautious", label: "Cautious", about: "Asks before it changes a file or runs anything but the tests." },
  { id: "balanced", label: "Balanced", about: "Changes files freely, asks before each command." },
  { id: "auto", label: "Auto", about: "A second model checks each command against what you asked for, and asks you only when it can’t tell." },
  { id: "free", label: "Free", about: "Runs commands without a check. Still asks before it pushes or deletes." },
];

const meta = {
  title: "Components/Projects/PresetMenu",
  component: PresetMenu,
  parameters: { vizier: { id: "D97", replaces: null } },
  excludeStories: ["PRESETS"],
  args: { value: "auto", label: "What Linus may do here", options: PRESETS, onChoose: () => {}, onOpenSettings: () => {} },
  render: (args) => {
    const [value, setValue] = useState(args.value);
    return <PresetMenu {...args} value={value} onChoose={setValue} />;
  },
  decorators: [(Story) => <div className="h-400 w-340 bg-panel p-20">{Story()}</div>],
} satisfies Meta<typeof PresetMenu>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Closed: Story = {};

/** The settings changed, or can't be used: the person is asked about it. */
export const Waiting: Story = { args: { value: "cautious", warn: true } };

export const Open: Story = {
  play: async ({ canvasElement }) => {
    await userEvent.click(within(canvasElement).getByRole("button", { name: "What Linus may do here: Auto" }));
    await waitFor(() => expect(screen.getByRole("menuitemradio", { name: /^Auto/ })).toHaveFocus());
  },
};

export const Chosen: Story = {
  play: async ({ canvasElement }) => {
    const button = within(canvasElement).getByRole("button");
    await userEvent.click(button);
    await userEvent.click(await screen.findByRole("menuitemradio", { name: /^Balanced/ }));
    await expect(button).toHaveAccessibleName("What Linus may do here: Balanced");
    await expect(screen.queryByRole("menu")).toBeNull();
    await userEvent.click(button);
    await userEvent.keyboard("{Escape}");
    await expect(screen.queryByRole("menu")).toBeNull();
  },
};
