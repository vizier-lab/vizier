import type { Meta, StoryObj } from "@storybook/react-vite";
import { IconButton } from "../IconButton/IconButton";
import { TextLink } from "../TextLink/TextLink";
import { Table } from "../Table/Table";
import { ServerRow } from "./ServerRow";

const meta = {
  title: "Components/Integrations & settings/ServerRow",
  component: ServerRow,
  tags: ["approved"],
  parameters: { vizier: { id: "X62", replaces: "webui/app/routes/integrations-mcp.tsx" } },
  args: { name: "github", transport: "remote", target: "https://api.githubcopilot.com/mcp", state: "connected", category: "github", tools: 34, enabled: true, onEnabledChange: () => {} },
  decorators: [
    (Story) => (
      <div className="w-630">
        <Table label="MCP servers" columns={[{ label: "Server", width: 220 }, { label: "Status", width: 160 }, { label: "Category", width: 120 }, { label: "Tools", width: 60 }, { label: "On" }]}>
          {Story()}
        </Table>
      </div>
    ),
  ],
} satisfies Meta<typeof ServerRow>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Connected: Story = {};

/** Servers the whole install shares, as someone who manages one agent sees them: what each is for, never where it is. */
export const Global: Story = {
  render: () => (
    <>
      <ServerRow name="github" description="Issues, pull requests and code in our organization" state="connected" category="github" tools={38} enabled onEnabledChange={() => {}} switchLabel="Connect github" />
      <ServerRow name="handbook" description="Search the company handbook" state="disabled" stateLabel="Not connected" category="handbook" enabled={false} onEnabledChange={() => {}} switchLabel="Connect handbook" />
      <ServerRow name="files" state="disabled" stateLabel="Name already in use" category="files" enabled={false} switchDisabled onEnabledChange={() => {}} switchLabel="Connect files" />
      <ServerRow name="linear" description="Read and update the product backlog" state="turned-off" category="linear" enabled onEnabledChange={() => {}} action={<IconButton variant="ghost" size="sm" icon="close" aria-label="Disconnect linear" />} />
    </>
  ),
};

/** Stopped for every agent: only taking it away is left. Someone who may change that gets a link. */
export const TurnedOff: Story = {
  args: { state: "turned-off", stateLabel: <TextLink href="#settings">Turned off in Settings</TextLink>, action: <IconButton variant="ghost" size="sm" icon="trash" aria-label="Remove github" /> },
};

/** The MCP servers table. */
export const Table4: Story = {
  name: "Servers",
  render: () => (
    <>
      <ServerRow name="github" transport="remote" target="https://api.githubcopilot.com/mcp" state="connected" category="github" tools={34} enabled onEnabledChange={() => {}} />
      <ServerRow name="filesystem" transport="local" target="npx @modelcontextprotocol/server-filesystem" state="connected" category="filesystem" tools={11} enabled onEnabledChange={() => {}} />
      <ServerRow name="linear" transport="remote" target="https://mcp.linear.app/sse" state="reconnecting" detail="timed out listing tools · retry in 20s" category="linear" enabled onEnabledChange={() => {}} />
      <ServerRow name="scratchpad" transport="local" target="uvx scratch-mcp" state="disabled" category="scratchpad_mcp" enabled={false} onEnabledChange={() => {}} />
    </>
  ),
};
