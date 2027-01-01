import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { Button } from "../Button/Button";
import { MockupActions } from "../MockupCard/MockupCard";
import { DecisionRow } from "./DecisionRow";

const meta = {
  title: "Components/Projects/DecisionRow",
  component: DecisionRow,
  parameters: { vizier: { id: "D93", replaces: null } },
  args: {
    id: "AD1",
    title: "Drop a slow client and let it catch up",
    state: "waiting",
    options: [
      { name: "Drop it, then replay", good: "One slow client can’t hold up a turn.", bad: "Events need numbers, and we keep a buffer.", chosen: true },
      { name: "Wait for everyone", good: "Nothing is ever missed.", bad: "This is the stall we’re fixing.", chosen: false },
      { name: "Give it a larger buffer", good: "A small change.", bad: "Only delays the same stall.", chosen: false },
    ],
    facts: [
      { label: "Why", text: "A turn can’t finish while it waits for any client." },
      { label: "Costs us", text: "Up to 500 events in memory for each conversation." },
      { label: "To undo", text: "Hard. Every client will rely on the numbers." },
      { label: "Wrong if", text: "Replaying 500 events takes more than a second." },
    ],
    onChoose: () => {},
    open: true,
    onOpenChange: () => {},
    action: (
      <div className="flex justify-end gap-8">
        <MockupActions state="waiting" onApprove={() => {}} onAskForChanges={() => {}} />
      </div>
    ),
  },
  render: function Row(args) {
    const [open, setOpen] = useState(args.open);
    return <DecisionRow {...args} open={open} onOpenChange={setOpen} />;
  },
  decorators: [(Story) => <div className="w-640 max-w-full p-8">{Story()}</div>],
} satisfies Meta<typeof DecisionRow>;

export default meta;
type Story = StoryObj<typeof meta>;

export const NeedsYou: Story = {};
export const Approved: Story = { args: { state: "approved", note: "Approved 31 Dec", open: false, onChoose: undefined, action: undefined } };
export const ChangesAskedFor: Story = { args: { state: "asked", open: false } };
/** Its check ran, and showed what the decision said would make it wrong. */
export const DidNotHold: Story = { args: { state: "failed", action: <Button size="sm">Tell the agent what to do</Button> } };
