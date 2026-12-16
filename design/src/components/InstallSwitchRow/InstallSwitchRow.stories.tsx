import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, fn, userEvent, within } from "storybook/test";
import { InstallSwitchRow, type InstallSwitchRowProps } from "./InstallSwitchRow";

const meta = {
  title: "Components/Integrations & settings/InstallSwitchRow",
  component: InstallSwitchRow,
  tags: ["needs-review"],
  parameters: { vizier: { id: "X107" } },
  args: { kind: "shell", name: "Shell", description: "Run commands on the machine running Vizier", usage: "2 agents", checked: true, onCheckedChange: fn() },
  decorators: [(Story) => <div className="w-860 max-w-full">{Story()}</div>],
} satisfies Meta<typeof InstallSwitchRow>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {
  play: async ({ args, canvasElement }) => {
    await userEvent.click(within(canvasElement).getByRole("switch", { name: "Shell allowed" }));
    await expect(args.onCheckedChange).toHaveBeenCalledWith(false);
  },
};

export const Off: Story = { args: { checked: false, usage: "Stopped on 2 agents" } };

/** While a change is being saved. */
export const Busy: Story = { args: { busy: true } };

/** A kind without a logo, and more text than fits. */
export const LongText: Story = {
  args: {
    kind: "workspace",
    name: "Google Workspace for the whole organization and its contractors",
    description: "Gmail, Calendar, Drive, Docs and Sheets, with everything each of them can read and write on behalf of the person whose account was connected",
    usage: "128 agents",
  },
};

/** Something that can be edited: its name opens it. */
export const Editable: Story = {
  args: { kind: undefined, name: "github", description: "Issues, pull requests and code in our organization", usage: "3 agents", onOpen: fn(), selected: true, switchLabel: "github on" },
  play: async ({ args, canvasElement }) => {
    await userEvent.click(within(canvasElement).getByRole("button", { name: "Edit github" }));
    await expect(args.onOpen).toHaveBeenCalled();
  },
};

/** A rule rather than a thing: nothing in front. */
export const NoLogo: Story = {
  args: {
    leading: null,
    name: "Agents can have their own servers",
    description: "Anyone who manages an agent can add servers to it, including local ones, which run commands on the machine running Vizier.",
    usage: "3 agents",
    switchLabel: "Agents can have their own servers",
  },
};

const ADDONS: Pick<InstallSwitchRowProps, "kind" | "name" | "description" | "usage">[] = [
  { kind: "brave_search", name: "Brave Search", description: "Search the web and the news with Brave Search", usage: "2 agents" },
  { kind: "http", name: "HTTP", description: "Fetch webpages and call HTTP APIs, so the agent can read and post to the web", usage: "4 agents" },
  { kind: "office", name: "Office", description: "Read and create Word, Excel and PDF files", usage: "2 agents" },
  { kind: "searxng", name: "SearXNG", description: "Search the web and the news through a SearXNG instance", usage: <span className="text-faint">Not in use</span> },
];

function Rows() {
  const [off, setOff] = useState<string[]>(["Office"]);
  return (
    <div className="flex flex-col">
      {ADDONS.map((a) => (
        <InstallSwitchRow key={a.kind} {...a} checked={!off.includes(a.name)} onCheckedChange={(on) => setOff(on ? off.filter((n) => n !== a.name) : [...off, a.name])} />
      ))}
    </div>
  );
}

/** Settings › Addons. */
export const List: Story = { render: () => <Rows /> };

/** Who uses it moves under the name. */
export const Phone: Story = { render: () => <Rows />, globals: { viewport: { value: "mobile1" } } };
