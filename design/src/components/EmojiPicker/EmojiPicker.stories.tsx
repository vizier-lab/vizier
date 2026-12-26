import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, userEvent, within } from "storybook/test";
import { AddReaction, Reaction } from "../Reaction/Reaction";
import { DEFAULT_RECENT } from "./emoji";
import { EmojiPicker } from "./EmojiPicker";

const meta = {
  title: "Components/Actions & inputs/EmojiPicker",
  component: EmojiPicker,
  tags: ["approved"],
  parameters: { vizier: { id: "X78", replaces: null } },
  args: { onSelect: () => {}, trigger: <AddReaction /> },
  decorators: [(Story) => <div className="h-480 w-360 p-24">{Story()}</div>],
} satisfies Meta<typeof EmojiPicker>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Open from the add-reaction button; the pick lands as a Reaction. */
export const Default: Story = {
  render: function Render(args) {
    const [picked, setPicked] = useState<string[]>(["👍"]);
    return (
      <div className="flex items-center gap-6">
        {picked.map((e) => (
          <Reaction key={e} emoji={e} count={1} mine />
        ))}
        <EmojiPicker {...args} onSelect={(e) => setPicked((p) => (p.includes(e) ? p : [...p, e]))} />
      </div>
    );
  },
};

export const Open: Story = { args: { open: true } };
export const NoRecent: Story = { args: { open: true, recent: [] } };

/** The starting picks are found in the set, spelled as a reaction spells them. */
export const StartingRecent: Story = {
  args: { open: true },
  beforeEach: () => localStorage.removeItem("vizier.emoji.recent"),
  play: async () => {
    const recent = await within(document.body).findByRole("group", { name: "Recent" });
    await expect(within(recent).getAllByRole("option").map((o) => o.textContent)).toEqual(DEFAULT_RECENT);
  },
};

/** Search reaches the whole set, and the preview names what Enter would pick. */
export const Search: Story = {
  args: { open: true },
  play: async () => {
    const page = within(document.body);
    await userEvent.type(await page.findByRole("combobox", { name: "Search emoji" }), "flag indonesia");
    await expect(await page.findByRole("option", { name: "flag: Indonesia" })).toHaveAttribute("aria-selected", "true");
  },
};

/** No room below: it opens above the trigger, clear of what sits under it. */
export const AtTheBottom: Story = {
  args: { open: true },
  decorators: [(Story) => <div className="fixed bottom-80 left-24">{Story()}</div>],
};
