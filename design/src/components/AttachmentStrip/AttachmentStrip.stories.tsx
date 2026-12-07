import type { Meta, StoryObj } from "@storybook/react-vite";
import { FileCard } from "../FileCard/FileCard";
import { UserMessage } from "../UserMessage/UserMessage";
import { AttachmentStrip } from "./AttachmentStrip";

import CHART from "../../stories/flame-after.svg?url";

const cards = [
  <FileCard key="png" name="spend-by-vendor.png" size="64 KB" action="open" preview={{ kind: "image", src: CHART }} />,
  <FileCard
    key="csv"
    name="vendors.csv"
    size="6 KB"
    action="open"
    preview={{ kind: "table", rows: [["vendor", "q3_spend"], ["Vendor B", "41,210"], ["Vendor A", "28,940"], ["Vendor D", "12,005"]] }}
  />,
  <FileCard key="xlsx" name="q3-vendor-spend.xlsx" size="18 KB" action="download" />,
  <FileCard key="md" name="summary.md" size="2 KB" action="open" preview={{ kind: "lines", text: "# Q3 vendor spend\n\nVendor B leads at £41k.\nINV-2207 looks billed twice." }} />,
  <FileCard key="zip" name="invoices-q3.zip" size="1.4 MB" action="download" />,
];

const meta = {
  title: "Components/Chat/AttachmentStrip",
  component: AttachmentStrip,
  tags: ["approved"],
  parameters: { vizier: { id: "D69", replaces: "ImageGallery and FilePeek on messages" } },
  args: { label: "5 files", children: cards },
  decorators: [(Story) => <div className="w-480">{Story()}</div>],
} satisfies Meta<typeof AttachmentStrip>;

export default meta;
type Story = StoryObj<typeof meta>;

/** More than fit: the row scrolls, fading at the edge with more. Hover for the arrows. */
export const Many: Story = {};

/** Two: no fade, no arrows. */
export const Few: Story = { args: { label: "2 files", children: cards.slice(1, 3) } };

/** In a person's bubble, under the text: the cards take the page colour. */
export const InABubble: Story = {
  render: () => (
    <UserMessage
      name="You"
      seed="ganes"
      time="14:02"
      attachments={
        <AttachmentStrip label="2 files" onSurface>
          {cards.slice(1, 3)}
        </AttachmentStrip>
      }
    >
      Can you check these against the Q3 budget?
    </UserMessage>
  ),
};
