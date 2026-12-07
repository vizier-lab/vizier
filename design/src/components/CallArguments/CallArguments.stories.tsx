import type { Meta, StoryObj } from "@storybook/react-vite";
import { CallArguments } from "./CallArguments";

const meta = {
  title: "Components/Chat/CallArguments",
  component: CallArguments,
  tags: ["approved"],
  parameters: { vizier: { id: "D67", replaces: null } },
  args: {
    value: { bundle: "infra", path: "vector-dbs/summary.md", body: "| Database | p50 | p99 | RAM |" },
    onCopy: () => {},
  },
  decorators: [(Story) => <div className="w-480 rounded-lg bg-surface p-12">{Story()}</div>],
} satisfies Meta<typeof CallArguments>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Short: Story = {};

/** A tool with many arguments: long text clamped, word lists as tags, nested values folded. */
export const Many: Story = {
  args: {
    value: {
      parent: { database_id: "1f2c9a7e-55b0-4c1d-9d0e-2b7f6e3a8c11" },
      title: "Vector database benchmark, December",
      properties: { Status: { select: { name: "Draft" } }, Owner: { people: [{ id: "u_31" }] }, Due: { date: { start: "2026-12-14" } } },
      tags: ["infra", "benchmarks", "qdrant", "sqlite-vec"],
      children: [
        { type: "heading_2", text: "Results" },
        { type: "table", rows: 4 },
        { type: "paragraph", text: "Qdrant leads at p99." },
        { type: "paragraph", text: "sqlite-vec is close at p50." },
        { type: "divider" },
        { type: "paragraph", text: "Method in the appendix." },
        { type: "paragraph", text: "Raw numbers attached." },
      ],
      description:
        "Compares p50 and p99 query latency and resident memory for Qdrant, sqlite-vec and pgvector on the 1M vector set, with the same HNSW parameters on each, run three times on the staging box and averaged.",
      icon: null,
      archived: false,
      limit: 8,
    },
  },
};
