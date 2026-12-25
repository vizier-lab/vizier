import type { Meta, StoryObj } from "@storybook/react-vite";
import { TooltipBubble } from "../Tooltip/Tooltip";
import { ContextButton, ContextMeter, ContextRing } from "./ContextRing";

const meta = {
  title: "Components/Chat/ContextRing",
  component: ContextRing,
  tags: ["approved"],
  parameters: { vizier: { id: "X36", replaces: null } },
  args: { used: 156000, window: 200000, detail: "claude-sonnet-5-5 · checkpoints automatically" },
  decorators: [(Story) => <div className="p-48">{Story()}</div>],
} satisfies Meta<typeof ContextRing>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Hover or focus it. */
export const Default: Story = {};

/** Empty, filling, nearly full. */
export const Levels: Story = {
  render: (args) => (
    <div className="flex items-center gap-16">
      {[0, 24000, 100000, 156000, 196000].map((u) => (
        <ContextRing key={u} {...args} used={u} />
      ))}
    </div>
  ),
};

/** With its tooltip showing, as on hover. */
export const Hover: Story = {
  render: (args) => (
    <div className="flex flex-col items-center gap-6">
      <TooltipBubble label="156k of 200k tokens" detail={args.detail} />
      <ContextRing {...args} />
    </div>
  ),
};

/** As the button that opens the model picker: known, with a thinking effort, not known yet, and with a model that is gone. */
export const AsButton: Story = {
  render: () => (
    <div className="flex items-center gap-16">
      <ContextButton model="deepseek/deepseek-v4.1-flash" context={{ used: 71000, window: 200000 }} />
      <ContextButton model="anthropic/claude-opus-5-6" context={{ used: 241000, window: 1000000 }} level="High" />
      <ContextButton model="claude-sonnet-5-6" />
      <ContextButton model="stale/model" unavailable />
    </div>
  ),
};

/** The top of the model picker. */
export const Meter: Story = { render: () => <ContextMeter used={71000} window={200000} className="w-320" /> };
