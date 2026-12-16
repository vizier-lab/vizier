import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { AppHeader } from "./AppHeader";
import { IconButton } from "../IconButton/IconButton";

const meta = {
  title: "Components/Apps/AppHeader",
  component: AppHeader,
  parameters: { vizier: { id: "A1", replaces: null } },
  args: { name: "Habits", icon: "square-check", subline: "v4 · edited 2m ago" },
} satisfies Meta<typeof AppHeader>;

export default meta;
type Story = StoryObj<typeof meta>;

function Interactive(args: React.ComponentProps<typeof AppHeader>) {
  const [locked, setLocked] = useState(args.lock?.locked ?? false);
  const [open, setOpen] = useState(false);
  return (
    <AppHeader
      {...args}
      subline={locked ? "v4 · locked" : args.subline}
      lock={{ locked, onToggle: () => setLocked((v) => !v) }}
      history={{ open, onToggle: () => setOpen((v) => !v) }}
      menu={<IconButton variant="ghost" icon="more" aria-label="App menu" />}
    />
  );
}

export const Default: Story = { render: Interactive };
export const Locked: Story = { render: Interactive, args: { lock: { locked: true, onToggle: () => {} } } };
export const Draft: Story = {
  args: { name: "Untitled app", icon: null, draft: true, subline: "draft · nothing built yet" },
  render: (args) => <AppHeader {...args} menu={<IconButton variant="ghost" icon="more" aria-label="App menu" />} />,
};
