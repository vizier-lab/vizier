import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, userEvent, within } from "storybook/test";
import { EntryRow } from "../EntryRow/EntryRow";
import { TextLink } from "../TextLink/TextLink";
import { JournalEntryRow } from "./JournalEntryRow";

const changes = (
  <>
    <EntryRow name="vizier/releasing" mono detail="Memory" fact="Updated" href="#a" />
    <EntryRow name="vizier/desktop-builds" mono detail="Memory" fact="New" href="#b" />
    <EntryRow name={<span title="It no longer exists">vizier/test-commands</span>} mono detail="Memory" fact="Removed" off />
  </>
);

const foot = (
  <>
    <TextLink href="#chat">Open the chat</TextLink> · Waiting for the next dream · $0.004
  </>
);

const meta = {
  title: "Components/Agents & dreams/JournalEntryRow",
  component: JournalEntryRow,
  tags: ["needs-review"],
  parameters: {
    vizier: { id: "X118", replaces: "DreamJournalEntry" },
    docs: { description: { component: "One entry of an agent's learning journal. What was learned is the headline; a press opens what else it learned, what it noticed, what it changed and whether a dream reviewed it." } },
  },
  args: {
    time: "14:05",
    headline: "Releases are tagged from develop, after the changelog is generated.",
    source: "Release prep",
    changes,
    foot,
  },
  decorators: [
    (Story) => (
      <ul className="@container flex w-640 max-w-full flex-col px-8">
        <Story />
      </ul>
    ),
  ],
} satisfies Meta<typeof JournalEntryRow>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Lesson: Story = {
  play: async ({ canvasElement }) => {
    const row = within(canvasElement).getByRole("button", { name: /Releases are tagged/ });
    await expect(row).toHaveAttribute("aria-expanded", "false");
    await userEvent.click(row);
    await expect(within(canvasElement).getByRole("heading", { name: "Changed" })).toBeVisible();
  },
};

export const SeveralLessons: Story = {
  args: {
    defaultOpen: true,
    lessons: ["The desktop app is built last, because it needs the tag."],
    noticed: ["Ran the same five changelog steps by hand again."],
  },
};

export const OnlyNoticed: Story = {
  args: {
    time: "09:48",
    headline: "Noticed: Collected merged pull requests and grouped them by type, step by step. Third time this week.",
    tone: "soft",
    source: "Changelog for 0.19",
    changes: undefined,
  },
};

export const Dream: Story = {
  args: {
    time: "03:00",
    headline: "Reviewed 4 entries and tidied 3 memories",
    dream: true,
    source: "Dream",
    report: "Two memories about running tests said almost the same thing, so they are one now. An older one named a command that no longer exists.",
    foot: "Took 2 minutes · $0.02",
    defaultOpen: true,
  },
};

export const Running: Story = {
  args: { time: "14:31", headline: "Reviewing 3 entries", dream: true, live: true, source: "Dreaming now", changes: undefined, foot: undefined },
};

export const Failed: Story = {
  args: {
    ...Dream.args,
    headline: "Stopped before it finished",
    tone: "failed",
    report: "The model provider did not answer. What it had changed is kept. The next dream reviews the rest.",
  },
};

export const ChatNotAvailable: Story = {
  args: { headline: "The staging database is reset every Sunday night.", source: "Chat not available", foot: "Reviewed by the dream today at 03:00 · $0.002" },
};

/** Where a link from a memory's history lands. */
export const Highlighted: Story = { args: { highlighted: true } };
