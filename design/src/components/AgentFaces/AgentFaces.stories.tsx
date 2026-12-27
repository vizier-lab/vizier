import type { Meta, StoryObj } from "@storybook/react-vite";
import { AgentFaces, FaceTile, type Face } from "./AgentFaces";

const faces: Face[] = [
  { agentId: "archivist", name: "Archivist" },
  { agentId: "herald", name: "Herald", state: "failed" },
  { agentId: "scout", name: "Scout", state: "working" },
  { agentId: "talos", name: "Talos" },
  { agentId: "ledger", name: "Ledger" },
];

const meta = {
  title: "Components/Agents & dreams/AgentFaces",
  component: AgentFaces,
  parameters: {
    vizier: { id: "X300", replaces: null },
    docs: { description: { component: "A row of agent faces on Home: pressing one chooses who the message goes to." } },
  },
  args: { label: "Send to", faces, selected: "archivist", onSelect: () => {} },
  decorators: [(Story) => <div className="w-640">{Story()}</div>],
} satisfies Meta<typeof AgentFaces>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Few: Story = {};

export const Many: Story = {
  args: { children: <FaceTile label="All 48" mark="+43" /> },
};

export const Phone: Story = {
  args: { faces: faces.slice(0, 4), children: <FaceTile label="New" aria-label="New agent" /> },
  decorators: [(Story) => <div className="w-360">{Story()}</div>],
};

export const Loading: Story = { args: { loading: true } };
