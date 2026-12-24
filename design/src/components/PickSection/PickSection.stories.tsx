import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, fn, userEvent, within } from "storybook/test";
import { Icon } from "../../icons/Icon";
import { IntegrationLogo } from "../IntegrationLogo/IntegrationLogo";
import { PickSection } from "./PickSection";

const meta = {
  title: "Components/Agents/PickSection",
  component: PickSection,
  parameters: {
    vizier: { id: "X131", replaces: null },
    docs: { description: { component: "What goes in an export, or comes from a file, one switch per thing. Past 12 the group is one row that opens its own list." } },
  },
  args: {
    title: "Channels",
    noun: ["channel", "channels"],
    items: [
      { id: "1", name: "Discord", lead: <IntegrationLogo kind="discord" size={24} /> },
      { id: "2", name: "Telegram", lead: <IntegrationLogo kind="telegram" size={24} /> },
    ],
    picked: ["1"],
    onPick: fn(),
  },
  render: function Render(args) {
    const [picked, setPicked] = useState(args.picked);
    return <PickSection {...args} picked={picked} onPick={(id, on) => setPicked(on ? [...picked, id] : picked.filter((p) => p !== id))} />;
  },
} satisfies Meta<typeof PickSection>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await expect(page.getByRole("switch", { name: "Discord" })).toBeChecked();
    await userEvent.click(page.getByRole("switch", { name: "Telegram" }));
    await expect(page.getByRole("switch", { name: "Telegram" })).toBeChecked();
  },
};

/** More than 12: one row, with how many are included. */
export const Many: Story = {
  args: {
    title: "Schedules",
    description: "Each stays on or off as it is.",
    noun: ["schedule", "schedules"],
    lead: <Icon name="calendar" />,
    items: Array.from({ length: 64 }, (_, i) => ({ id: String(i), name: ["Morning brief", "Standup notes", "Weekly review"][i] ?? `Schedule ${i + 1}` })),
    picked: ["0", "1"],
    onOpenAll: fn(),
  },
  play: async ({ canvasElement, args }) => {
    const row = within(canvasElement).getByRole("button", { name: /64 schedules/ });
    await expect(row).toHaveTextContent("2 included");
    await userEvent.click(row);
    await expect(args.onOpenAll).toHaveBeenCalled();
  },
};

/** One that can't be included says why. */
export const Blocked: Story = {
  args: {
    title: "What it gathered",
    noun: ["part", "parts"],
    items: [
      { id: "m", name: "Memories", detail: "42 documents", lead: <Icon name="memory" /> },
      { id: "h", name: "Chat history", detail: "Your role can’t share conversations", lead: <Icon name="chat" />, blocked: true },
    ],
    picked: ["m"],
  },
};
