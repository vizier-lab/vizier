import type { Meta, StoryObj } from "@storybook/react-vite";
import { CallGlyphIcon } from "../CallIcons/CallIcons";
import { TrailHead } from "./TrailHead";

const meta = {
  title: "Components/Chat/TrailHead",
  component: TrailHead,
  tags: ["approved"],
  parameters: { vizier: { id: "D50", replaces: null } },
  args: { state: "live", agentName: "Archivist", title: "Look up the 0.9 milestone" },
  argTypes: { state: { control: "inline-radio", options: ["live", "done", "failed"] } },
  decorators: [(Story) => <div className="w-480">{Story()}</div>],
} satisfies Meta<typeof TrailHead>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Working: a spinner, words that shimmer, the tools used so far with the newest live. */
export const Live: Story = {
  args: {
    tools: (
      <>
        <CallGlyphIcon glyph={{ icon: "memory" }} size={13} />
        <CallGlyphIcon glyph={{ brand: "github" }} size={13} className="text-live-text" />
      </>
    ),
  },
};

const used = (
  <>
    <CallGlyphIcon glyph={{ icon: "globe" }} size={13} />
    <CallGlyphIcon glyph={{ icon: "memory" }} size={13} />
    <CallGlyphIcon glyph={{ brand: "github" }} size={13} />
  </>
);

/** Done: "worked", the tools it used and how long, still. */
export const Done: Story = { args: { state: "done", title: "worked", tools: used, counts: "4.5s" } };

export const Failed: Story = { args: { state: "failed", title: "failed after 12.0s" } };

export const Stopped: Story = { args: { state: "done", title: "stopped", counts: "30.2s" } };

/** Collapsed: one line with ›. */
export const Collapsed: Story = { args: { state: "done", title: "worked", tools: used, counts: "18.4s", expanded: false } };
