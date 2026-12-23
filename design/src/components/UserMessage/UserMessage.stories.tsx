import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { AttachmentStrip } from "../AttachmentStrip/AttachmentStrip";
import { FileCard } from "../FileCard/FileCard";
import { MentionChip } from "../MentionChip/MentionChip";
import { UserMessage } from "./UserMessage";

const meta = {
  title: "Components/Chat/UserMessage",
  component: UserMessage,
  tags: ["approved"],
  parameters: { vizier: { id: "D43", replaces: "webui/app/components/chat_bubble.tsx" } },
  args: { name: "You", seed: "ganes", time: "14:02", children: "Compare the three vector databases we tested last week and file a summary in memory." },
  decorators: [(Story) => <div className="w-640">{Story()}</div>],
} satisfies Meta<typeof UserMessage>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

export const WithSkill: Story = { args: { skill: "code-review", children: "PR #418 — the queue refactor" } };

export const WithAttachments: Story = {
  args: {
    children: "What changed between these two runs?",
    attachments: (
      <AttachmentStrip label="2 files" onSurface>
        <FileCard name="bench-old.csv" size="12 KB" action="open" preview={{ kind: "table", rows: [["db", "p99"], ["qdrant", "19"], ["pgvector", "48"]] }} />
        <FileCard name="bench-new.csv" size="9 KB" action="open" preview={{ kind: "table", rows: [["db", "p99"], ["qdrant", "14"], ["pgvector", "31"]] }} />
      </AttachmentStrip>
    ),
  },
};

/** Sent by an app's page on the person's press (spec 072 frame O). */
export const FromAnApp: Story = {
  args: {
    children: "Import these ticks from my old tracker.",
    attachments: (
      <AttachmentStrip label="1 file" onSurface>
        <FileCard name="habits-export.csv" size="2 KB" action="open" />
      </AttachmentStrip>
    ),
    from: { name: "Habits", icon: "square-check" },
  },
};

/** Someone else in a Workspace: on the left, avatar first. */
export const OtherPerson: Story = { args: { side: "left", name: "Maya", seed: "maya", children: "The billing lock is back." } };

/** It names the signed-in person: a lapis edge on the bubble, and the name as a chip. */
export const Mentioned: Story = {
  args: {
    side: "left",
    name: "Maya",
    seed: "maya",
    mentioned: true,
    children: (
      <>
        <MentionChip handle="ganes" tone="you" /> can you take the rollback?
      </>
    ),
  },
};

/** Sent while the agent works: it goes into the turn in progress at the agent's next step. */
export const Queued: Story = { args: { children: "Also check the retry path", queued: {} } };

/** Sent with Ctrl+Enter (or `/queue`) while the agent works: it runs as a new turn after this one, unless it is sent now. */
export const QueuedAsNewTurn: Story = {
  render: function Render(args) {
    const [mode, setMode] = useState<"queue" | "steer">("queue");
    return (
      <UserMessage {...args} queued={{ mode, onSendNow: () => setMode("steer") }}>
        Then draft the release notes
      </UserMessage>
    );
  },
};

/** Sending it now did not reach the agent: it is still queued. */
export const SendNowDidNotWork: Story = { args: { children: "Then draft the release notes", queued: { mode: "queue", onSendNow: () => {}, failed: true } } };

/** A queued skill has to start its own turn, so there is nothing to press. */
export const QueuedSkill: Story = { args: { children: "v2.4", skill: "release-notes", queued: { mode: "queue" } } };

/** A Discord or Telegram conversation: who is connected to a Vizier user, and who is not. */
export const PlatformSenders: Story = {
  render: () => (
    <div className="flex flex-col gap-24">
      <UserMessage name="rin" sender="connected" time="14:02">
        Can you check the deploy?
      </UserMessage>
      <UserMessage name="Kai" seed="552013874411" sender="unregistered" time="14:03">
        me too
      </UserMessage>
    </div>
  ),
};
