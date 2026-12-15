import type { Meta, StoryObj } from "@storybook/react-vite";
import { FileCard } from "../FileCard/FileCard";
import { MenuItem } from "../MenuItem/MenuItem";
import { MoreMenu } from "../MoreMenu/MoreMenu";
import { FileGallery } from "./FileGallery";

import AFTER from "../../stories/flame-after.svg?url";
import BEFORE from "../../stories/flame-before.svg?url";

const menu = (name: string) => (
  <MoreMenu size="sm" label={`More for ${name}`}>
    <MenuItem label="Details" />
    <MenuItem label="Download" />
    <MenuItem label="Delete" tone="danger" />
  </MoreMenu>
);

const FILES = [
  <FileCard key="a" look="gallery" action="open" name="spend-by-vendor.png" meta="2 hours ago" preview={{ kind: "image", src: AFTER }} menu={menu("spend-by-vendor.png")} />,
  <FileCard
    key="b"
    look="gallery"
    action="open"
    name="vendors.csv"
    meta="Today"
    preview={{ kind: "table", rows: [["vendor", "q3_spend", "open"], ["Vendor B", "41,210", "2"], ["Vendor A", "28,940", "0"], ["Vendor D", "12,005", "1"], ["Vendor C", "9,870", "0"]] }}
    menu={menu("vendors.csv")}
  />,
  <FileCard
    key="c"
    look="gallery"
    action="open"
    name="summary.md"
    meta="Today"
    preview={{ kind: "lines", text: "# Q3 vendor spend\n\nVendor B leads at 41k.\nINV-2207 looks billed\ntwice; flagged.\n\n## Next\n\n- Ask for a credit note\n- Check October" }}
    menu={menu("summary.md")}
  />,
  <FileCard key="d" look="gallery" action="open" name="invoices-q3-all-vendors-reconciled-final.zip" meta="Today" menu={menu("invoices-q3-all-vendors-reconciled-final.zip")} />,
  <FileCard key="e" look="gallery" action="open" name="before.png" meta="Today" preview={{ kind: "image", src: BEFORE }} menu={menu("before.png")} />,
  <FileCard key="f" look="gallery" action="open" name="report.pdf" failed failedLabel="File is missing" menu={menu("report.pdf")} />,
  <FileCard key="g" look="gallery" action="open" name="notes.txt" meta="Today" loading menu={menu("notes.txt")} />,
];

const meta = {
  title: "Components/Surfaces & data/FileGallery",
  component: FileGallery,
  tags: ["needs-review"],
  parameters: {
    vizier: { id: "X111", replaces: null },
    docs: { description: { component: "An agent's files as pictures of themselves, in groups by when they changed. A press opens the preview; the “…” holds the rest." } },
  },
  args: { title: "Today", children: FILES },
  decorators: [(Story) => <div className="w-860 max-w-full">{Story()}</div>],
} satisfies Meta<typeof FileGallery>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Every kind of card: a picture, a table, text, no preview, missing, loading. */
export const Default: Story = {};

/** Two across on a phone. */
export const Phone: Story = { decorators: [(Story) => <div className="w-360">{Story()}</div>] };
