import type { Meta, StoryObj } from "@storybook/react-vite";
import { ActivityStrip } from "./ActivityStrip";

const meta = {
  title: "Components/Projects/ActivityStrip",
  component: ActivityStrip,
  parameters: { vizier: { id: "D82", replaces: null } },
  args: { state: "working", children: "Linus is running cargo test -p vizier-core", onDismiss: () => {}, onView: () => {} },
  decorators: [(Story) => <div className="w-640">{Story()}</div>],
} satisfies Meta<typeof ActivityStrip>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Working: Story = {};

export const Finished: Story = { args: { state: "finished", children: "Linus replied: Both requirements hold now." } };

export const Answered: Story = { args: { state: "answered", children: "Allowed once: git commit -m “fix(stream): evict lagged subscribers”" } };

/** A long step is cut; the buttons keep their place. */
export const Long: Story = { args: { children: "Linus is running cargo test --workspace --no-default-features --features channel-discord,channel-telegram -- --nocapture evicts_stalled_subscriber" } };
