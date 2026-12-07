import type { Meta, StoryObj } from "@storybook/react-vite";
import { CallArguments } from "../CallArguments/CallArguments";
import { ScriptCall } from "./ScriptCall";

const meta = {
  title: "Components/Chat/ScriptCall",
  component: ScriptCall,
  tags: ["approved"],
  parameters: { vizier: { id: "D52", replaces: null } },
  args: { name: "memory_search", args: '"vector db benchmark"', duration: "0.4s", state: "ok" },
  argTypes: { state: { control: "inline-radio", options: ["ok", "failed"] } },
  decorators: [(Story) => <div className="w-480 rounded-lg bg-surface p-12">{Story()}</div>],
} satisfies Meta<typeof ScriptCall>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Ok: Story = {};

export const Failed: Story = { args: { name: "memory_write", args: "infra/vector-dbs/summary.md", duration: "0.1s", state: "failed" } };

/** Four identical calls, grouped. */
export const Repeated: Story = { args: { name: "memory_read", repeat: 4, args: "infra/qdrant.md", duration: "0.9s" } };

/** A tool with many arguments: the headline one, then how many more. */
export const More: Story = { args: { name: "notion.create_page", args: '"Vector database benchmark, December"', more: 7, duration: "1.2s" } };

/** With its arguments, opened in a run's detail. */
export const Expandable: Story = {
  args: {
    name: "memory_write",
    args: "vector-dbs/summary.md",
    more: 2,
    duration: "0.2s",
    details: <CallArguments value={{ bundle: "infra", path: "vector-dbs/summary.md", body: "| Database | p50 | p99 | RAM |" }} onCopy={() => {}} />,
  },
};
