import type { Meta, StoryObj } from "@storybook/react-vite";
import { useEffect, useState } from "react";
import { SigilProfilesProvider } from "../../lib/SigilProfiles";
import { DrawingCard, FileCard } from "./FileCard";

// A placeholder chart, bundled so the catalogue works offline.
import CHART from "../../stories/flame-after.svg?url";

const meta = {
  title: "Components/Chat/FileCard",
  component: FileCard,
  tags: ["approved"],
  parameters: { vizier: { id: "D68", replaces: null } },
  args: { name: "spend-by-vendor.png", size: "64 KB", action: "open", preview: { kind: "image", src: CHART, alt: "Spend per vendor" } },
} satisfies Meta<typeof FileCard>;

export default meta;
type Story = StoryObj<typeof meta>;

/** An image: the picture, cropped from the top. */
export const Image: Story = {};

/** A table: its first rows. */
export const Table: Story = {
  args: {
    name: "vendors.csv",
    size: "6 KB",
    preview: { kind: "table", rows: [["vendor", "q3_spend"], ["Vendor B", "41,210"], ["Vendor A", "28,940"], ["Vendor D", "12,005"], ["Vendor C", "9,870"]] },
  },
};

/** Text: its first lines. */
export const Lines: Story = {
  args: { name: "summary.md", size: "2 KB", preview: { kind: "lines", text: "# Q3 vendor spend\n\nVendor B leads at £41k.\nINV-2207 looks billed\ntwice; flagged." } },
};

/** Nothing here can draw it: its name is the preview, and a press downloads it. */
export const NoPreview: Story = { args: { name: "q3-vendor-spend.xlsx", size: "18 KB", preview: undefined, action: "download" } };

/** A long name with no preview wraps, up to three lines. */
export const LongName: Story = { args: { name: "invoices-q3-2026-all-vendors-reconciled-final.zip", size: "1.4 MB", preview: undefined, action: "download" } };

/** In a conversation: hovering it offers to write about it, without opening it first. */
export const Reply: Story = { args: { onReply: () => {} } };

/** The preview is still loading. */
export const Loading: Story = { args: { name: "vendors.csv", size: "6 KB", preview: undefined, loading: true } };

/** The file can't be reached. */
export const Failed: Story = { args: { name: "report.pdf", preview: undefined, failed: true } };

/** In a gallery: as wide as its column, with a taller preview. See FileGallery. */
export const Gallery: Story = { args: { look: "gallery", meta: "2 hours ago" }, decorators: [(Story) => <div className="w-200">{Story()}</div>] };

/** An agent is drawing: the card holds the picture's place, in the agent's color. */
export const Drawing: Story = {
  render: () => (
    <SigilProfilesProvider profiles={{ herald: { color: "magenta" } }}>
      <DrawingCard agentId="herald" />
    </SigilProfilesProvider>
  ),
};

/** Then the picture takes that place, through the dots. */
export const Drawn: Story = {
  render: function Render(args) {
    const [done, setDone] = useState(false);
    useEffect(() => {
      const timer = setTimeout(() => setDone(true), 2500);
      return () => clearTimeout(timer);
    }, []);
    return <SigilProfilesProvider profiles={{ herald: { color: "magenta" } }}>{done ? <FileCard {...args} drawnBy="herald" /> : <DrawingCard agentId="herald" />}</SigilProfilesProvider>;
  },
};
