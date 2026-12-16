import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, userEvent, within } from "storybook/test";
import { UsagePopover } from "./UsagePopover";

const agent = (name: string, open = true) => ({
  agentId: name.toLowerCase(),
  name,
  href: open ? `#${name.toLowerCase()}` : undefined,
});

const meta = {
  title: "Components/Integrations & settings/UsagePopover",
  component: UsagePopover,
  tags: ["needs-review"],
  parameters: { vizier: { id: "X108" } },
  args: { agents: [agent("Atlas"), agent("Nova"), agent("Ops", false)], label: "3 agents", title: "3 agents with Shell" },
  decorators: [(Story) => <div className="flex h-400 justify-end">{Story()}</div>],
} satisfies Meta<typeof UsagePopover>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Closed: Story = {};

/** One the person may not open is a name without a link. Escape gives the focus back. */
export const Open: Story = {
  play: async ({ canvasElement }) => {
    const button = within(canvasElement).getByRole("button", { name: "3 agents" });
    await userEvent.click(button);
    const list = within(canvasElement.ownerDocument.body);
    const dialog = await list.findByRole("dialog", { name: "3 agents with Shell" });
    await expect(within(dialog).getAllByRole("link")).toHaveLength(2);
    await userEvent.keyboard("{Escape}");
    await expect(list.queryByRole("dialog")).toBeNull();
    await expect(button).toHaveFocus();
    await userEvent.click(button);
  },
};

export const One: Story = { args: { agents: [agent("Atlas")], label: "1 agent", title: "1 agent with SearXNG" } };

const crowd = Array.from({ length: 100 }, (_, i) => agent(`Agent ${i + 1}`));

/** A long list scrolls inside the panel. */
export const Hundred: Story = {
  args: { agents: crowd, label: "100 agents", title: "100 agents with HTTP" },
  play: async ({ canvasElement }) => {
    await userEvent.click(within(canvasElement).getByRole("button", { name: "100 agents" }));
  },
};

export const OnAPhone: Story = {
  ...Hundred,
  globals: { viewport: { value: "mobile1" } },
};
