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

/** The agent says what a command is for, which is easier to judge than the command. */
export const WithIntent: Story = {
  args: {
    intent: "Check that the mockups’ scripts have no errors",
    target: "node -e 'const fs = require(\"fs\"); for (const f of fs.readdirSync(\"mockups\")) new Function(fs.readFileSync(`mockups/${f}`, \"utf8\"))'",
    reason: "It runs code or another command that is given to it, so it can’t be checked first.",
    rule: "always:node -e *",
  },
};

/** Only the same line again is allowed: anything wider would let other deletions through. */
export const ExactCommand: Story = {
  args: { title: "Run a command that deletes?", intent: "Clear the old build before a clean one", target: "rm -rf dist", reason: "`rm -rf dist` deletes or discards things for good, so it asks first.", rule: "exact:rm -rf dist" },
};

/** No rule would stop the question: a file that may hold secrets, or a command the project itself asks about. */
export const NoRule: Story = {
  args: { title: "Open a file that may hold secrets?", target: ".env", reason: ".env may hold credentials, so it asks first.", rule: undefined },
};

export const Answering: Story = { args: { busy: "once" } };
