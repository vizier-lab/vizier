import type { Meta, StoryObj } from "@storybook/react-vite";
import { SidebarAgent } from "./SidebarAgent";

const meta = {
  title: "Components/Shell/SidebarAgent",
  component: SidebarAgent,
  tags: ["approved"],
  parameters: { vizier: { id: "D1", replaces: null } },
  args: { agentId: "archivist", name: "Archivist", state: "running", detail: "replying" },
  decorators: [(Story) => <div className="w-256 bg-shell py-12 pr-12">{Story()}</div>],
} satisfies Meta<typeof SidebarAgent>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Idle and live: the state is a dot and a word under the name. */
export const Live: Story = { args: { agentId: "joker", name: "Joker", state: "live" } };

export const Running: Story = {};

/** Waiting on a retry: the detail is the fact worth knowing. */
export const Failed: Story = { args: { agentId: "scribe", name: "Scribe", state: "failed", detail: "retry in 40s" } };

/** Someone else's agent: the level sits beside the name, explained on hover. */
export const Shared: Story = {
  args: {
    agentId: "herald",
    name: "Herald",
    state: "live",
    level: "Collaborator",
    levelDescription: "You can chat and read its memory, files and tasks.",
  },
};

/** The menu is open, or the page open lives in it: the header is lifted. */
export const Open: Story = { args: { agentId: "joker", name: "Joker", state: "live", active: true } };
