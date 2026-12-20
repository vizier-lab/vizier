import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { AudioPlayer } from "../AudioPlayer/AudioPlayer";
import { Delivery, DeliveryBundle, DeliveryDocument, DeliveryFooter, DeliveryPictures, DeliveryRow, DeliveryVideo } from "./Delivery";

// Placeholder pictures, bundled so the catalogue works offline.
import AFTER from "../../stories/flame-after.svg?url";
import BEFORE from "../../stories/flame-before.svg?url";

const meta = {
  title: "Components/Chat/Delivery",
  component: DeliveryDocument,
  tags: ["approved"],
  parameters: { vizier: { id: "D72", replaces: null } },
  args: {
    name: "summary.md",
    size: "2 KB",
    preview: { kind: "lines", text: "# Q4 spend summary\n\nTotal spend was $48,210,\ndown 6% on Q3.\n\nHosting held flat; contractor\nspend fell as the migration\nwrapped up." },
    onOpen: () => {},
    onDownload: () => {},
  },
  decorators: [(Story) => <div className="w-560">{Story()}</div>],
} satisfies Meta<typeof DeliveryDocument>;

export default meta;
type Story = StoryObj<typeof meta>;

/** One document: its first page on the left, Open and Download on the right. */
export const Document: Story = {};

/** A table: its first rows. */
export const Table: Story = {
  args: {
    name: "spend-q4.csv",
    size: "6 KB",
    preview: { kind: "table", rows: [["date", "item", "amount"], ["2026-10-03", "Hosting", "1240.00"], ["2026-10-08", "Contractors", "9800.00"], ["2026-10-14", "Refund", "0.00"]] },
  },
};

/** Nothing here can draw it: the type stands in for the preview, and Download is the main action. */
export const Unknown: Story = { args: { name: "site-export.zip", size: "4.6 MB", preview: undefined, onOpen: undefined } };

/** The preview is on its way. */
export const Loading: Story = { args: { preview: undefined, loading: true } };

/** The file has gone. */
export const Failed: Story = { args: { name: "report.pdf", preview: undefined, failed: true } };

const pictures = (n: number) => Array.from({ length: n }, (_, i) => ({ src: i % 2 ? BEFORE : AFTER, name: `cover-${i + 1}.svg` }));

/** One picture fills the card. */
export const Picture: Story = { render: () => <DeliveryPictures pictures={pictures(1)} meta="SVG · 12 KB" onOpen={() => {}} onDownload={() => {}} /> };

/** Two pictures side by side. */
export const TwoPictures: Story = { render: () => <DeliveryPictures pictures={pictures(2)} meta="SVG" onOpen={() => {}} onDownload={() => {}} /> };

/** Three: one large, two beside it. */
export const ThreePictures: Story = { render: () => <DeliveryPictures pictures={pictures(3)} meta="SVG" onOpen={() => {}} onDownload={() => {}} /> };

/** Past four, the fourth counts the rest. */
export const ManyPictures: Story = { render: () => <DeliveryPictures pictures={pictures(6)} meta="SVG" onOpen={() => {}} onDownload={() => {}} /> };

/** A video, playing in place once pressed. */
export const Video: Story = {
  render: function Render() {
    const [on, setOn] = useState(false);
    return (
      <DeliveryVideo
        name="walkthrough.mp4"
        meta="MP4 · 8.4 MB"
        duration="0:42"
        onPlay={() => setOn(true)}
        playing={on ? <div className="flex aspect-video items-center justify-center bg-surface type-small text-muted">the caller's video plays here</div> : undefined}
        onDownload={() => {}}
      />
    );
  },
};

/** A recording: the audio player, without a box of its own, and the footer. */
export const Audio: Story = {
  render: function Render() {
    const [playing, setPlaying] = useState(false);
    return (
      <Delivery>
        <AudioPlayer bare playing={playing} onPlayingChange={setPlaying} position={38} duration={134} />
        <DeliveryFooter name="intro-voiceover.mp3" meta="MP3 · 2.1 MB" onDownload={() => {}} />
      </Delivery>
    );
  },
};

/** Mixed kinds, or many files: one card, a row each, and the rest in place on a press. */
export const Bundle: Story = {
  render: () => (
    <DeliveryBundle label="6 files" onDownloadAll={() => {}}>
      {[
        <DeliveryRow key="a" name="summary.md" meta="MD · 2 KB" thumb={{ kind: "lines", text: "# Q4 spend summary\n\nTotal spend was\n$48,210, down 6%" }} onOpen={() => {}} onDownload={() => {}} />,
        <DeliveryRow key="b" name="chart.svg" meta="SVG · 12 KB" thumb={{ kind: "image", src: AFTER }} onOpen={() => {}} onDownload={() => {}} />,
        <DeliveryRow key="c" name="walkthrough.mp4" meta="MP4 · 8.4 MB" thumb={{ kind: "video" }} onOpen={() => {}} onDownload={() => {}} />,
        <DeliveryRow key="d" name="budget-2027.xlsx" meta="XLSX · 18 KB" onDownload={() => {}} />,
        <DeliveryRow key="e" name="notes-from-call.txt" meta="TXT · 1 KB" thumb={{ kind: "lines", text: "Call with finance\n- refund was real" }} onOpen={() => {}} onDownload={() => {}} />,
        <DeliveryRow key="f" name="old-report.pdf" failed />,
      ]}
    </DeliveryBundle>
  ),
};
