import type { Meta, StoryObj } from "@storybook/react-vite";
import { CommandRun } from "./CommandRun";

const meta = {
  title: "Components/Projects/CommandRun",
  component: CommandRun,
  parameters: { vizier: { id: "D86", replaces: null } },
  args: {
    command: "cargo test -p vizier-core stream",
    state: "done",
    exitCode: 0,
    duration: "1.4s",
    by: "Linus",
    output: "running 2 tests\ntest agents::stream_tests::emits_events_in_order ... ok\ntest agents::stream_tests::evicts_stalled_subscriber ... ok\n\ntest result: ok. 2 passed; 0 failed",
    open: true,
    onOpenChange: () => {},
  },
  decorators: [(Story) => <div className="w-396">{Story()}</div>],
} satisfies Meta<typeof CommandRun>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Passed: Story = {};
export const Failed: Story = { args: { exitCode: 101, output: "test webhooks::backoff_doubles ... FAILED" } };
export const Running: Story = { args: { state: "running", exitCode: undefined, duration: undefined, output: "", onStop: () => {} } };
export const Reviewed: Story = { args: { command: "npm install howler", reviewed: "Sound effects need an audio library.", output: "added 1 package" } };
export const Closed: Story = { args: { open: false } };
