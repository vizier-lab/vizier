import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, fn, screen, userEvent, within } from "storybook/test";
import { ChoicePick, type Choice } from "./ChoicePick";

type Availability = "off" | "available" | "default" | "required";

const options: Choice<Availability>[] = [
  { value: "off", label: "Off", hint: "No agent can use it" },
  { value: "available", label: "Available", hint: "Owners add it to their agents" },
  { value: "default", label: "On by default", hint: "Agents have it. Owners can turn it off" },
  { value: "required", label: "Required", hint: "Agents have it. Owners can’t turn it off" },
];

const meta = {
  title: "Components/Integrations & settings/ChoicePick",
  component: ChoicePick<Availability>,
  tags: ["needs-review"],
  parameters: { vizier: { id: "X138" } },
  args: { label: "Availability of Shell", value: "available", options, onChange: fn() },
} satisfies Meta<typeof ChoicePick<Availability>>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {
  play: async ({ args, canvasElement }) => {
    await userEvent.click(within(canvasElement).getByRole("button", { name: "Availability of Shell: Available" }));
    await userEvent.click(await screen.findByRole("menuitemradio", { name: /Required/ }));
    await expect(args.onChange).toHaveBeenCalledWith("required");
  },
};

/** It binds people. */
export const Strong: Story = { args: { value: "required", tone: "strong" } };

export const Off: Story = { args: { value: "off", tone: "quiet" } };

export const Busy: Story = { args: { busy: true } };

export const Working: Story = {
  render: (args) => {
    const [value, setValue] = useState<Availability>("available");
    return <ChoicePick {...args} value={value} onChange={setValue} tone={value === "required" ? "strong" : value === "off" ? "quiet" : undefined} />;
  },
};
