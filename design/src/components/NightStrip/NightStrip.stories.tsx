import type { Meta, StoryObj } from "@storybook/react-vite";
import { NightStrip, type Night } from "./NightStrip";

const M = [1, 6, 5, 7, 6, 5, 2, 6, 5, 0, 7, 5, 5, 2, 2, 6, 5, 1, 7, 6, 2, 6, 0, 1, 1, 6, 0, 2, 2, 2];
const CORE = new Set([10, 21]);

const night = (memories: number, i: number): Night => ({
  memories,
  core: CORE.has(i),
  failed: i === 26,
  hint: `Night ${i + 1}, ${i === 26 ? "failed" : memories === 0 ? "no dream" : `${memories} ${memories === 1 ? "memory" : "memories"}`}${CORE.has(i) ? ", Core changed" : ""}`,
});

const meta = {
  title: "Components/Visualisation/NightStrip",
  component: NightStrip,
  tags: ["needs-review"],
  parameters: { vizier: { id: "X69", replaces: "webui/app/routes/agent-dream.tsx" } },
  args: { nights: M.map(night), from: "Sep 21", to: "Next dream tonight at 03:00", onSelectNight: () => {} },
  decorators: [(Story) => <div className="w-720 max-w-full">{Story()}</div>],
} satisfies Meta<typeof NightStrip>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Hover or focus says what a night did; a ring is a change to Core. */
export const Default: Story = {};

/** Busy nights, and a dream running now. */
export const Many: Story = {
  args: { nights: M.map((m, i) => ({ ...night(m * 28, i), live: i === M.length - 1 })), to: "Dreaming now" },
};

export const Phone: Story = {
  decorators: [(Story) => <div className="w-340">{Story()}</div>],
};
