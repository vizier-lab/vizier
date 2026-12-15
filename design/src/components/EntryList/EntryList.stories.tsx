import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, userEvent, within } from "storybook/test";
import { EntryRow } from "../EntryRow/EntryRow";
import { SettingsSection } from "../SettingsSection/SettingsSection";
import { EntryList } from "./EntryList";

const FUNCTIONS = ["fetch_invoices", "match_vendor", "post_summary", "read_mailbox", "archive_thread", "convert_currency", "check_duplicates"];
const rows = (names: string[]) => names.map((name, i) => <EntryRow key={name} name={name} mono fact={`${214 - i * 23} runs`} href={`#${name}`} />);

const meta = {
  title: "Components/Surfaces & data/EntryList",
  component: EntryList,
  tags: ["needs-review"],
  parameters: {
    vizier: { id: "X109", replaces: null },
    docs: { description: { component: "A group of rows. A long group shows its first rows and says how many there are; the rest is on a page of its own, or opens in place." } },
  },
  args: { "aria-label": "Functions", children: rows(FUNCTIONS.slice(0, 4)) },
  decorators: [(Story) => <div className="w-760 max-w-full px-8">{Story()}</div>],
} satisfies Meta<typeof EntryList>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** Cut short: the last row goes to all of them. */
export const ShowAll: Story = { args: { showAll: { total: 1140, href: "#all" } } };

/** A small group opens in place instead. */
export const InPlace: Story = {
  render: function Render(args) {
    const [all, setAll] = useState(false);
    return (
      <EntryList {...args} showAll={all ? undefined : { total: FUNCTIONS.length, onSelect: () => setAll(true) }}>
        {rows(all ? FUNCTIONS : FUNCTIONS.slice(0, 3))}
      </EntryList>
    );
  },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await userEvent.click(page.getByRole("button", { name: /Show all 7/ }));
    await expect(page.getAllByRole("listitem")).toHaveLength(7);
  },
};

/** How a page is built: sections with a name at the left and their rows at the right. */
export const Page: Story = {
  render: () => (
    <div className="flex flex-col">
      <SettingsSection id="functions" title="Functions" description="Code it wrote for itself.">
        <EntryList aria-label="Functions" showAll={{ total: 140, href: "#functions" }}>
          {rows(FUNCTIONS.slice(0, 4))}
        </EntryList>
      </SettingsSection>
      <SettingsSection id="files" title="Files">
        <EntryList aria-label="Files">
          <EntryRow name="orders.csv" mono fact="Yesterday" href="#orders" />
          <EntryRow name="summary.md" mono fact="3 December" href="#summary" />
        </EntryList>
      </SettingsSection>
    </div>
  ),
};
