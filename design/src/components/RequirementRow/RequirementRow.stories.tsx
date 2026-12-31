import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { Button } from "../Button/Button";
import { RequirementRow, type RequirementStatus } from "./RequirementRow";

const meta = {
  title: "Components/Projects/RequirementRow",
  component: RequirementRow,
  parameters: { vizier: { id: "D83", replaces: null } },
  args: {
    id: "R1",
    children: "A turn finishes even when a client stops reading.",
    status: "proven",
    check: { text: "cargo test -p vizier-core evicts_stalled_subscriber", command: true },
    why: "Passed today at 11:44, exit 0, on a3f9c1e. Files unchanged since.",
    files: ["crates/vizier-core/src/agents/stream.rs", "crates/vizier-core/src/agents/stream_tests.rs"],
    onOpenFile: () => {},
    open: true,
    onOpenChange: () => {},
  },
  decorators: [(Story) => <div className="w-640 px-8">{Story()}</div>],
} satisfies Meta<typeof RequirementRow>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Proven: Story = {};

/** Its check is words, so only a person can say it holds. */
export const NeedsYou: Story = {
  args: {
    id: "FR-003",
    status: "waiting",
    children: "A client that reconnects is told it missed events.",
    check: { text: "Drop a client, reconnect, and expect one notice.", command: false },
    why: "This check is in words, and nobody has confirmed it yet.",
    files: ["crates/vizier-http/src/ws.rs"],
    action: <Button size="sm">It holds</Button>,
  },
};

export const NotTrueNow: Story = { args: { status: "broken", why: "stream.rs changed after the last run." } };

export const NoCheck: Story = { args: { status: "draft", check: undefined, why: "The check has not run yet.", files: [] } };

const ALL: RequirementStatus[] = ["draft", "agreed", "building", "proven", "waiting", "broken"];

/** Every status, closed. Press one to open it. */
export const Statuses: Story = {
  render: (args) => {
    const [open, setOpen] = useState<string | null>(null);
    return (
      <div>
        {ALL.map((status, i) => (
          <RequirementRow {...args} key={status} id={`R${i + 1}`} status={status} open={open === status} onOpenChange={(o) => setOpen(o ? status : null)} />
        ))}
      </div>
    );
  },
};
