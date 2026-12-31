import type { Meta, StoryObj } from "@storybook/react-vite";
import { ApprovalCard } from "./ApprovalCard";

const meta = {
  title: "Components/Projects/ApprovalCard",
  component: ApprovalCard,
  parameters: { vizier: { id: "D84", replaces: null } },
  args: {
    title: "Run a command?",
    target: "cargo clippy --workspace --all-targets",
    reason: "Commands ask under balanced.",
    rule: "shell:cargo *",
    onAnswer: () => {},
  },
  decorators: [(Story) => <div className="w-640">{Story()}</div>],
} satisfies Meta<typeof ApprovalCard>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** Something that asks under every preset: there is no rule to keep. */
export const AlwaysAsks: Story = {
  args: { title: "Send this out of your computer?", target: "git push origin fix-stream-backpressure", reason: "Pushing always asks, whatever the preset.", rule: undefined },
};

export const Answering: Story = { args: { busy: "once" } };
