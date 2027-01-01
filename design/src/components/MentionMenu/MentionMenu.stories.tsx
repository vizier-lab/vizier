import type { Meta, StoryObj } from "@storybook/react-vite";
import { MentionMenu } from "./MentionMenu";

const ENTITIES = [
  { kind: "artifact" as const, name: "report", note: "artifact" },
  { kind: "function" as const, name: "fetch_weather", note: "function" },
  { kind: "skill" as const, name: "summarize", note: "skill · agent" },
  { kind: "skill" as const, name: "onboarding", note: "skill · global" },
  { kind: "task" as const, name: "weekly-report", note: "task" },
  { kind: "memory" as const, name: "research/topics/energy", note: "memory" },
];

const meta = {
  title: "Components/Chat/MentionMenu",
  component: MentionMenu,
  tags: ["needs-review"],
  parameters: { vizier: { id: "X88", replaces: null } },
  args: { id: "mentions", label: "Links", items: ENTITIES, query: "", active: 0, onPick: () => {} },
  decorators: [(Story) => <div className="w-480 rounded-xl surface-lifted shadow-lift">{Story()}</div>],
} satisfies Meta<typeof MentionMenu>;

export default meta;
type Story = StoryObj<typeof meta>;

const MEMBERS = [
  { kind: "agent" as const, id: "archivist", name: "Archivist" },
  { kind: "agent" as const, id: "scribe", name: "Scribe", hint: "restarting" },
  { kind: "person" as const, id: "maya", name: "Maya" },
  { kind: "person" as const, id: "rafi", name: "Rafi" },
];

/** In a Workspace the same menu lists agents (their sigil) and people (their face). */
export const AgentsAndPeople: Story = {
  args: { label: "Agents and people", items: MEMBERS, query: "", active: 1 },
};

export const NoMemberMatches: Story = {
  args: { label: "Agents and people", items: [], query: "zed", emptyText: "Nobody in this Workspace is called “@zed”." },
};

/** Typed "[[" in the composer: the chat agent's artifacts, functions, skills, tasks and memory. */
export const EntityLinks: Story = {};

/** Filtering as "[[sum" is typed. */
export const Filtering: Story = { args: { items: ENTITIES.filter((e) => e.name.includes("sum")), query: "sum" } };

export const NoEntityMatches: Story = {
  args: {
    items: [],
    query: "zzz",
    emptyText: "Nothing matches “[[zzz”.",
  },
};

/** Typed "@" in a project: its files, its folders and the commands run lately. */
export const ProjectItems: Story = {
  args: {
    label: "Files, folders and runs",
    items: [
      { kind: "path", id: "crates/vizier-http/src/ws.rs", name: "crates/vizier-http/src/ws.rs" },
      { kind: "folder", id: "crates/vizier-http/", name: "crates/vizier-http/" },
      { kind: "run", id: "r1", name: "cargo test", note: "exit 101" },
    ],
    query: "",
  },
};
