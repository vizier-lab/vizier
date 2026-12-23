import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, within } from "storybook/test";
import { Button } from "../Button/Button";
import { EntryList } from "../EntryList/EntryList";
import { ShortcutRow } from "./ShortcutRow";

const meta = {
  title: "Components/Surfaces & data/ShortcutRow",
  component: ShortcutRow,
  tags: ["needs-review"],
  parameters: {
    vizier: { id: "X130", replaces: null },
    docs: { description: { component: "One action and its keys. The keys are the row's only control: press them and the row opens, waiting for new ones." } },
  },
  args: { name: "Search", keys: "Ctrl K", onRecord: fn() },
  decorators: [
    (Story) => (
      <div className="w-640 max-w-full px-8">
        <EntryList aria-label="Shortcuts">{Story()}</EntryList>
      </div>
    ),
  ],
} satisfies Meta<typeof ShortcutRow>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {
  play: async ({ canvasElement, args }) => {
    await userEvent.click(within(canvasElement).getByRole("button", { name: "Search: Ctrl K. Change" }));
    await expect(args.onRecord).toHaveBeenCalled();
  },
};

/** Every state side by side. */
export const Kinds: Story = {
  render: () => (
    <>
      <ShortcutRow name="Search" keys="Ctrl K" onRecord={() => {}} />
      <ShortcutRow name="New chat with…" detail="Pick an agent" onRecord={() => {}} />
      <ShortcutRow name="New chat" detail="Was Ctrl Shift O" keys="Ctrl J" onRecord={() => {}} />
      <ShortcutRow name="Open Companion" failed detail="Not working: another program uses Ctrl Shift Space" keys="Ctrl Shift Space" onRecord={() => {}} />
      <ShortcutRow name="Send" keys="Enter" />
      <ShortcutRow name="New chat" keys="⇧⌘O" onRecord={() => {}} />
    </>
  ),
};

/** Waiting for keys, and with keys that can't be used. */
export const Recording: Story = {
  render: () => (
    <>
      <ShortcutRow
        name="New chat"
        keys="Ctrl Shift O"
        onRecord={() => {}}
        recording={{
          note: "Include Ctrl or Alt, or use a function key.",
          actions: (
            <>
              <Button size="sm">Remove keys</Button>
              <Button size="sm">Cancel</Button>
            </>
          ),
        }}
      />
      <ShortcutRow
        name="Switch theme"
        onRecord={() => {}}
        recording={{
          held: "Ctrl B",
          note: "Ctrl B is already “Hide or show the sidebar”. Use it here and that one will have no keys.",
          actions: (
            <>
              <Button size="sm" variant="primary">
                Use it here
              </Button>
              <Button size="sm">Cancel</Button>
            </>
          ),
        }}
      />
      <ShortcutRow
        name="Pin or unpin"
        onRecord={() => {}}
        recording={{ held: "P", failed: true, note: "P is used for typing. Add Ctrl or Alt.", actions: <Button size="sm">Cancel</Button> }}
      />
    </>
  ),
};
