import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { AudioPlayer, sampleLevels } from "../AudioPlayer";
import { DeliveryBundle, DeliveryDocument, DeliveryPictures, DeliveryRow } from "../Delivery/Delivery";
import { MentionChip } from "../MentionChip/MentionChip";
import { ReactionMark } from "../ReactionMark/ReactionMark";
import { UserMessage } from "./UserMessage";
import PICTURE from "../../stories/flame-after.svg?url";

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
      <DeliveryBundle label="2 files" onDownloadAll={() => {}}>
        <DeliveryRow name="bench-old.csv" meta="CSV · 12 KB" thumb={{ kind: "table", rows: [["db", "p99"], ["qdrant", "19"], ["pgvector", "48"]] }} onOpen={() => {}} onDownload={() => {}} />
        <DeliveryRow name="bench-new.csv" meta="CSV · 9 KB" thumb={{ kind: "table", rows: [["db", "p99"], ["qdrant", "14"], ["pgvector", "31"]] }} onOpen={() => {}} onDownload={() => {}} />
      </DeliveryBundle>
    ),
  },
};

/** One picture: the same card as in the agent's reply. */
export const WithAPicture: Story = {
  args: {
    children: "Make this one warmer.",
    attachments: <DeliveryPictures pictures={[{ src: PICTURE, name: "cover.svg" }]} meta="SVG · 12 KB" onOpen={() => {}} onDownload={() => {}} />,
  },
};

/** A voice message is its player and nothing else: no words, so no bubble. */
export const Voice: Story = {
  args: {
    children: false,
    attachments: <AudioPlayer playing={false} onPlayingChange={() => {}} position={4} duration={11} levels={sampleLevels(48)} transcript="Compare the two runs and tell me which one to keep." />,
  },
};

/** Files alone, with nothing said about them. */
export const FilesOnly: Story = { args: { ...WithAttachments.args, children: false } };

/** Sent by an app's page on the person's press (spec 072 frame O). */
export const FromAnApp: Story = {
  args: {
    children: "Import these ticks from my old tracker.",
    attachments: (
      <DeliveryDocument name="habits-export.csv" size="2 KB" onOpen={() => {}} onDownload={() => {}} />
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

/** Sent while the agent works: Send now, then "Sending…" until the agent reads it. */
export const Waiting: Story = {
  render: function Render(args) {
    const [sending, setSending] = useState(false);
    return (
      <UserMessage {...args} queued={{ sending, onSendNow: () => setSending(true) }}>
        Then draft the release notes
      </UserMessage>
    );
  },
};

/** Sending it now did not reach the agent: it is still waiting. */
export const SendNowDidNotWork: Story = { args: { children: "Then draft the release notes", queued: { onSendNow: () => {}, failed: true } } };

/** A skill has to start its own turn, so there is nothing to press. */
export const WaitingSkill: Story = { args: { children: "v2.4", skill: "release-notes", queued: {} } };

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

/** An agent reacted to it. */
export const Reacted: Story = { args: { children: "I've booked it.", reactions: <ReactionMark emoji="👍" who="Aria" /> } };

/** No words, so no bubble: the reaction sits under the attachments. */
export const ReactedFilesOnly: Story = { args: { ...FilesOnly.args, reactions: <ReactionMark emoji="👀" who="Aria" /> } };

/** On the left, the reaction is on the bubble's other corner. */
export const ReactedOtherPerson: Story = { args: { ...OtherPerson.args, reactions: <ReactionMark emoji="✅" who="Aria" /> } };
