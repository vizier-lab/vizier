import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect } from "storybook/test";
import { SigilProfilesProvider } from "../../lib/SigilProfiles";
import { Thinking } from "./Thinking";

const meta = {
  title: "Components/Chat/Thinking",
  component: Thinking,
  tags: ["approved"],
  parameters: { vizier: { id: "D47", replaces: "webui/app/components/ThinkingIndicator.tsx" } },
  args: { children: "Archivist is thinking…" },
} satisfies Meta<typeof Thinking>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** Woken by a background report. */
export const Answering: Story = { args: { children: "Archivist is answering Scout's report…" } };

export const RunningTool: Story = { args: { children: "Archivist is running execute_python…" } };

/** The last dot takes the agent's color; a plain agent keeps the live color. */
export const InAgentColor: Story = {
  args: { agentId: "ledger", children: "Ledger is thinking…" },
  decorators: [(Story) => <SigilProfilesProvider profiles={{ ledger: { color: "blue" } }}>{Story()}</SigilProfilesProvider>],
  play: async ({ canvasElement }) => {
    const marks = [...canvasElement.querySelectorAll<HTMLElement>("[aria-hidden] > .bg-live")];
    expect(marks.length).toBeGreaterThan(0);
    for (const mark of marks) expect(mark.style.backgroundColor).not.toBe("");
  },
};
