import type { Meta, StoryObj } from "@storybook/react-vite";
import { AgentHeader } from "./AgentHeader";

const meta = {
  title: "Components/Chat/AgentHeader",
  component: AgentHeader,
  tags: ["approved"],
  parameters: { vizier: { id: "D44", replaces: "webui/app/components/MessageItem.tsx" } },
  args: { agentId: "archivist", name: "Archivist", time: "14:02" },
} satisfies Meta<typeof AgentHeader>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** The turn carried on after Vizier restarted. */
export const WithNote: Story = { args: { note: "resumed after a restart" } };

/** An agent with an uploaded picture: it takes the sigil's place. */
export const WithPicture: Story = {
  args: {
    image:
      "data:image/svg+xml;utf8," +
      encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" fill="#8a8a8a"/><circle cx="16" cy="13" r="6" fill="#d9d9d9"/><rect x="6" y="22" width="20" height="10" rx="5" fill="#d9d9d9"/></svg>'),
  },
};
