import type { Meta, StoryObj } from "@storybook/react-vite";
import { Button } from "../Button/Button";
import { SettleCard } from "./SettleCard";

const meta = {
  title: "Components/Projects/SettleCard",
  component: SettleCard,
  parameters: { vizier: { id: "D91", replaces: null } },
  args: {
    title: "3 things to settle before you can agree",
    items: [
      { key: "Q1", tag: "Q1", text: "Should the theme follow a person to their other devices?", action: <Button size="sm">Answer</Button> },
      { key: "FR-003", tag: "FR-003", text: "Has no scenario, so nobody can tell when it’s met.", action: <Button size="sm">Ask for one</Button> },
      { key: "us1", tag: "US1", text: "The mockup “Theme picker” isn’t approved.", action: <Button size="sm">Look</Button> },
    ],
    action: (
      <Button variant="primary" size="sm" disabled>
        Agree to this spec
      </Button>
    ),
  },
  decorators: [(Story) => <div className="w-640 max-w-full">{Story()}</div>],
} satisfies Meta<typeof SettleCard>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Waiting: Story = {};

/** Something the work rests on turned out wrong. */
export const Failed: Story = {
  args: {
    title: "A decision this plan rests on didn’t hold",
    failed: true,
    items: [{ key: "AD1", tag: "AD1", text: "Replaying took 3.1 s, and it had to stay under one.", action: <Button size="sm">Look</Button> }],
    action: undefined,
  },
};

export const Settled: Story = {
  args: { title: "Everything is settled", items: [], action: <Button variant="primary" size="sm">Agree to this spec</Button> },
};
