import type { Meta, StoryObj } from "@storybook/react-vite";
import flame from "../../stories/flame-after.svg";
import { StateGrid } from "../../stories/StateGrid";
import { UploadTile } from "./UploadTile";

const meta = {
  title: "Components/Chat/UploadTile",
  component: UploadTile,
  tags: ["approved"],
  parameters: { vizier: { id: "D76", replaces: "design/src/components/Attachment" } },
  args: { name: "site-north.jpg", amount: "4.8 MB", state: "ready", onRemove: () => {} },
  argTypes: { state: { control: "inline-radio", options: ["ready", "sending", "saving", "sent", "failed"] } },
} satisfies Meta<typeof UploadTile>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Ready: Story = { args: { picture: flame } };

export const Sending: Story = { args: { name: "walkthrough.mp4", kind: "video", state: "sending", amount: "80.6 of 212 MB", progress: 0.38 } };

/** All sent, not stored yet. */
export const Saving: Story = { args: { name: "walkthrough.mp4", kind: "video", state: "saving" } };

/** Stored: a retry of the message does not send it again. */
export const Sent: Story = { args: { picture: flame, state: "sent" } };

export const Failed: Story = { args: { name: "walkthrough.mp4", kind: "video", state: "failed", reason: "Connection dropped" } };

/** Refused when it was attached. It never holds the message back. */
export const OverTheLimit: Story = { args: { name: "raw-footage.mov", kind: "video", state: "failed", reason: "Over the 25 MB limit" } };

/** A long name and a long reason keep the tile's size. */
export const Long: Story = {
  args: { name: "2026-12-26 site visit, north gate, second attempt.heic", kind: "image", state: "failed", reason: "The connection to the server was lost." },
};

export const States: Story = {
  tags: ["!autodocs"],
  render: () => (
    <StateGrid
      rows={[Ready, Sending, Saving, Sent, Failed, OverTheLimit, Long].map((story) => ({
        cells: [{ label: String(story.args?.state ?? "ready"), node: <UploadTile {...meta.args} {...story.args} /> }],
      }))}
    />
  ),
};
