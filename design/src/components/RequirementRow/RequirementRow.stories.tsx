import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, within } from "storybook/test";
import { EntryList } from "../EntryList/EntryList";
import { RequirementRow } from "./RequirementRow";

const meta = {
  title: "Components/Agents/RequirementRow",
  component: RequirementRow,
  parameters: {
    vizier: { id: "X122", replaces: null },
    docs: {
      description: {
        component:
          "Something an imported agent needs from this install: an integration's key or a secret's value. Keys never travel in the file, so each is set up here through its usual form.",
      },
    },
  },
  args: { icon: "addons", name: "Brave Search", state: "needs_key", onSetUp: fn() },
  render: (args) => (
    <EntryList aria-label="Addons">
      <RequirementRow {...args} />
    </EntryList>
  ),
} satisfies Meta<typeof RequirementRow>;

export default meta;
type Story = StoryObj<typeof meta>;

export const NeedsKey: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByText("Needs its API key")).toBeInTheDocument();
    await userEvent.click(canvas.getByRole("button", { name: "Set up Brave Search" }));
    await expect(args.onSetUp).toHaveBeenCalled();
  },
};

export const NeedsToken: Story = {
  args: { icon: "mcp", name: "github", mono: true, purpose: "Reads issues for the digest", state: "needs_token" },
};

export const Secret: Story = {
  args: { icon: "key", name: "OPENWEATHER_KEY", mono: true, purpose: "For the weather function", state: "needs_value", setUpLabel: "Set value" },
};

/** Removed from its form: it won't come along. */
export const Removed: Story = { args: { removed: true } };

/** Create was refused while it was missing. */
export const Refused: Story = { args: { refused: true } };

export const Ready: Story = {
  args: { state: "ready" },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByRole("button", { name: "Edit Brave Search" })).toBeInTheDocument();
  },
};
