import type { Meta, StoryObj } from "@storybook/react-vite";
import { DayBars } from "./DayBars";

const VALUES = [0.12, 0.18, 0.09, 0.22, 0.16, 0.03, 0, 0.19, 0.24, 0.14, 0.2, 0.17, 0.05, 0.02, 0.21, 0.31, 0.15, 0.18, 0.23, 0.04, 0.01, 0.2, 0.16, 0.19, 0.26, 0.13, 0.06, 0.03, 0.22, 0.11];
const days = VALUES.map((value, i) => ({
  day: new Date(2026, 10, 16 + i).toLocaleDateString("en-US", { weekday: "short", month: "short", day: "numeric" }),
  value,
}));

const meta = {
  title: "Components/Visualisation/DayBars",
  component: DayBars,
  tags: ["needs-review"],
  parameters: { vizier: { id: "X112", replaces: "webui/app/routes/usage.tsx" } },
  args: { days, format: (v) => `$${v.toFixed(2)}`, from: "Nov 16", to: "Today", note: "Highest day $0.31", "aria-label": "Estimated cost per day" },
  decorators: [(Story) => <div className="w-720 max-w-full">{Story()}</div>],
} satisfies Meta<typeof DayBars>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Usage. Hover a bar for its day. */
export const Default: Story = {};

/** One activity picked: its part of each day is at the foot of the bar. */
export const PartPicked: Story = {
  args: { days: days.map((d, i) => ({ ...d, part: d.value * (0.3 + ((i * 13) % 7) / 20) })), partName: "Scheduled", note: "Scheduled at the foot of each bar" },
};

export const Week: Story = { args: { days: days.slice(-7), from: "Dec 9" } };

export const Phone: Story = {
  decorators: [(Story) => <div className="w-340">{Story()}</div>],
};
