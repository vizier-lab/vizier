import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, within } from "storybook/test";
import { IconButton } from "../IconButton/IconButton";
import { TextLink } from "../TextLink/TextLink";
import { GlobalServerRow } from "./GlobalServerRow";

const meta = {
  title: "Components/Integrations & settings/GlobalServerRow",
  component: GlobalServerRow,
  tags: ["needs-review"],
  parameters: { vizier: { id: "X109" } },
  args: { name: "github", description: "Issues, pull requests and code in our organization", state: "connected", tools: 38, connected: true, onConnectedChange: fn() },
  decorators: [(Story) => <div className="w-560 max-w-full rounded-xl border border-border bg-surface">{Story()}</div>],
} satisfies Meta<typeof GlobalServerRow>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Connected: Story = {
  play: async ({ args, canvasElement }) => {
    await userEvent.click(within(canvasElement).getByRole("switch", { name: "Connect github" }));
    await expect(args.onConnectedChange).toHaveBeenCalledWith(false);
  },
};

export const NotConnected: Story = { args: { state: "disabled", stateLabel: "Not connected", tools: undefined, connected: false } };

/** The agent has a server of its own by this name. */
export const NameTaken: Story = { args: { state: "disabled", stateLabel: "Name already in use", tools: undefined, connected: false, disabled: true } };

export const Down: Story = { args: { state: "failed", tools: undefined, detail: "it cannot be reached" } };

/** Only leaving it is left. Someone who may turn it on again gets a link. */
export const TurnedOff: Story = {
  args: {
    state: "turned-off",
    stateLabel: <TextLink href="#settings">Turned off in Settings</TextLink>,
    tools: undefined,
    action: <IconButton variant="ghost" size="sm" icon="close" aria-label="Disconnect github" />,
  },
};

export const List: Story = {
  render: () => (
    <div className="divide-y divide-border">
      <GlobalServerRow name="github" description="Issues, pull requests and code in our organization" state="connected" tools={38} connected onConnectedChange={() => {}} />
      <GlobalServerRow name="handbook" description="Search the company handbook" state="disabled" stateLabel="Not connected" connected={false} onConnectedChange={() => {}} />
      <GlobalServerRow name="linear" description="No description" state="turned-off" connected onConnectedChange={() => {}} action={<IconButton variant="ghost" size="sm" icon="close" aria-label="Disconnect linear" />} />
    </div>
  ),
};

export const Phone: Story = { ...List, globals: { viewport: { value: "mobile1" } } };
