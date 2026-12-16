import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, userEvent, within } from "storybook/test";
import { EntryList } from "../EntryList/EntryList";
import { FileTypeTag } from "../FileTypeTag/FileTypeTag";
import { MenuItem } from "../MenuItem/MenuItem";
import { MoreMenu } from "../MoreMenu/MoreMenu";
import { Switch } from "../Switch/Switch";
import { EntryRow } from "./EntryRow";

const meta = {
  title: "Components/Surfaces & data/EntryRow",
  component: EntryRow,
  tags: ["needs-review"],
  parameters: {
    vizier: { id: "X113", replaces: null },
    docs: { description: { component: "The one row of an agent's pages: a name, what it is, one fact and at most one control. Everything else about it is one press away." } },
  },
  args: { name: "Morning brief", detail: "Every weekday at 08:00", fact: "Ran 2 hours ago", href: "#brief" },
  decorators: [
    (Story) => (
      <div className="w-640 max-w-full px-8">
        <EntryList aria-label="Tasks">{Story()}</EntryList>
      </div>
    ),
  ],
} satisfies Meta<typeof EntryRow>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

function Switched({ name, start }: { name: string; start: boolean }) {
  const [on, setOn] = useState(start);
  return <EntryRow name={name} detail="Every weekday at 08:00" fact={on ? "Ran 2 hours ago" : "Paused"} href="#task" off={!on} action={<Switch checked={on} onCheckedChange={setOn} aria-label={name} />} />;
}

/** Every kind of row side by side. */
export const Kinds: Story = {
  render: () => (
    <>
      <EntryRow name="Morning brief" detail="Every weekday at 08:00" fact="Ran 2 hours ago" href="#a" />
      <EntryRow name="fetch_invoices" mono detail="Reads new invoices from the mailbox" fact="214 runs" href="#b" />
      <EntryRow lead={<FileTypeTag file="orders.csv" />} name="orders.csv" fact="Yesterday" href="#c" />
      <EntryRow lead="08:00" name="Vendor check" detail="Weekly report" fact="Failed" tone="failed" href="#d" />
      <EntryRow name="Publish the summary" detail="Asks before it posts" fact="Waiting for you" tone="waiting" href="#e" />
      <EntryRow name="The one being shown" fact="3 documents" onSelect={() => {}} selected />
      <Switched name="Inbox sweep" start />
      <Switched name="Old digest" start={false} />
      <EntryRow
        name="billing-api"
        mono
        fact="12 tools"
        href="#f"
        action={
          <MoreMenu label="More for billing-api">
            <MenuItem label="Rename" />
            <MenuItem label="Remove" tone="danger" />
          </MoreMenu>
        }
      />
      <EntryRow name="Nothing to open" detail="A row that only tells" fact="4.1 MB" />
    </>
  ),
};

/** Given children, the row opens in place. */
export const Opens: Story = {
  args: {
    name: "invoices",
    detail: "How vendors bill, and what was disputed",
    fact: "14 documents",
    href: undefined,
    children: (
      <EntryList aria-label="Documents in invoices">
        <EntryRow name="vendor-b.md" mono fact="Yesterday" href="#vendor-b" />
        <EntryRow name="disputes.md" mono fact="3 December" href="#disputes" />
      </EntryList>
    ),
  },
  play: async ({ canvasElement }) => {
    const row = within(canvasElement).getByRole("button", { name: /invoices/ });
    await expect(row).toHaveAttribute("aria-expanded", "false");
    await userEvent.click(row);
    await expect(row).toHaveAttribute("aria-expanded", "true");
    await expect(within(canvasElement).getByText("vendor-b.md")).toBeVisible();
  },
};

/** In a narrow list what it is goes under the name; the fact stays at the right. */
export const Narrow: Story = {
  decorators: [(Story) => <div className="w-320">{Story()}</div>],
  render: () => (
    <>
      <EntryRow name="Morning brief for the whole finance team" detail="Every weekday at 08:00, in Discord" fact="2 hours ago" href="#a" />
      <EntryRow name="Vendor check" detail="Weekly report" fact="Failed" tone="failed" href="#b" />
      <Switched name="Inbox sweep" start />
    </>
  ),
};
