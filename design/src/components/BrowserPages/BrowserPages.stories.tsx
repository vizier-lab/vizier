import type { Meta, StoryObj } from "@storybook/react-vite";
import { AttachmentStrip } from "../AttachmentStrip/AttachmentStrip";
import { FileCard } from "../FileCard/FileCard";
import { BrowserPages } from "./BrowserPages";

import PICTURE from "../../stories/flame-after.svg?url";

const meta = {
  title: "Components/Chat/BrowserPages",
  component: BrowserPages,
  tags: ["approved"],
  parameters: { vizier: { id: "D71" } },
  args: {
    count: 3,
    meta: "fares.example · last at 14:09",
    thumbnail: PICTURE,
    children: (
      <AttachmentStrip label="3 pages">
        <FileCard untyped name="Where to next?" size="fares.example" action="open" preview={{ kind: "image", src: PICTURE }} />
        <FileCard untyped name="Sign in" size="fares.example/login" action="open" preview={{ kind: "image", src: PICTURE }} />
        {/* A page whose picture was cleared from the conversation's files. */}
        <FileCard untyped name="3 flights to Singapore" size="fares.example/search" action="open" />
      </AttachmentStrip>
    ),
  },
  decorators: [(Story) => <div className="w-640">{Story()}</div>],
} satisfies Meta<typeof BrowserPages>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Closed: Story = {};

export const Opened: Story = { args: { defaultOpen: true } };
