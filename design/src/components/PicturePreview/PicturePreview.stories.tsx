import type { Meta, StoryObj } from "@storybook/react-vite";
import { AttachmentStrip } from "../AttachmentStrip/AttachmentStrip";
import { FileCard } from "../FileCard/FileCard";
import { PicturePreview, PicturePreviews } from "./PicturePreview";

// Placeholder pictures, bundled so the catalogue works offline.
import AFTER from "../../stories/flame-after.svg?url";
import BEFORE from "../../stories/flame-before.svg?url";

const meta = {
  title: "Components/Chat/PicturePreview",
  component: PicturePreview,
  tags: ["approved"],
  parameters: { vizier: { id: "X144", replaces: null } },
  args: { src: AFTER, name: "spend-by-vendor.svg", meta: "SVG · 64 KB", width: 360, height: 225 },
} satisfies Meta<typeof PicturePreview>;

export default meta;
type Story = StoryObj<typeof meta>;

/** A wide picture. */
export const Wide: Story = {};

/** A tall one, with a name too long for it. */
export const Tall: Story = { args: { width: 200, height: 320, name: "poster-for-the-autumn-release.svg" } };

/** Rest on a card: the whole picture shows over it, and the next card swaps it at once. */
export const OnCards: Story = {
  render: () => (
    <PicturePreviews>
      <div className="flex h-480 items-end">
        <AttachmentStrip label="2 files">
          <FileCard name="after.svg" size="12 KB" action="open" preview={{ kind: "image", src: AFTER }} />
          <FileCard name="before.svg" size="12 KB" action="open" preview={{ kind: "image", src: BEFORE }} />
        </AttachmentStrip>
      </div>
    </PicturePreviews>
  ),
};
