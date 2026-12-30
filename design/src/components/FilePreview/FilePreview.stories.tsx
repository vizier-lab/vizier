import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState, type ComponentProps } from "react";
import { expect, fn, userEvent, waitFor, within } from "storybook/test";
import { Button } from "../Button/Button";
import { Modal } from "../Dialog/Dialog";
import { FilterTabs } from "../FilterTabs/FilterTabs";
import { KeyValueList } from "../KeyValueList/KeyValueList";
import { Table } from "../Table/Table";
import { TableRow } from "../TableRow/TableRow";
import { TextLink } from "../TextLink/TextLink";
import { FilePreview, FilePreviewNote } from "./FilePreview";

import CHART from "../../stories/flame-after.svg?url";

const DATA = [
  ["qdrant", "4.1", "19", "6.8 GB", "best filtering"],
  ["sqlite-vec", "6.9", "31", "2.2 GB", "embedded, no service"],
  ["pgvector", "5.3", "48", "7.4 GB", "HNSW rebuild is slow"],
  ["lancedb", "5.0", "27", "3.1 GB", "filtered search fixed in 0.19"],
];

const body = (
  <Table label="p99-results.csv" dense columns={[{ label: "db" }, { label: "p50 ms" }, { label: "p99 ms" }, { label: "RAM @2.1M" }, { label: "notes" }]}>
    {DATA.map((r) => (
      <TableRow key={r[0]} cells={r} />
    ))}
  </Table>
);

const details = (
  <>
    <KeyValueList
      items={[
        { label: "From", value: <TextLink href="#chat">vector-db-review</TextLink> },
        { label: "Type", value: "CSV" },
        { label: "Size", value: "4 KB" },
        { label: "Changed", value: "Today, 14:02" },
        { label: "Version", value: "3" },
      ]}
    />
    <TextLink tone="danger" size="ui" className="self-start">
      Delete this file
    </TextLink>
  </>
);

const meta = {
  title: "Components/Chat/FilePreview",
  component: FilePreview,
  tags: ["needs-review"],
  parameters: { vizier: { id: "X37", replaces: "webui/app/components/AttachmentPreviewModal.tsx" } },
  args: {
    name: "p99-results.csv",
    details,
    onDownload: () => {},
    onOpenInTab: () => {},
    onClose: () => {},
    onPrevious: () => {},
    onNext: () => {},
    files: [
      { name: "flame-before.png", onSelect: () => {} },
      { name: "p99-results.csv", current: true, onSelect: () => {} },
      { name: "release-notes.md", onSelect: () => {} },
    ],
    children: body,
  },
  decorators: [(Story) => <div className="h-640 w-1000 max-w-full overflow-hidden rounded-xl border border-border">{Story()}</div>],
} satisfies Meta<typeof FilePreview>;

export default meta;
type Story = StoryObj<typeof meta>;

/** A table, with the Table/Text switch in the header. */
export const Dialog: Story = {
  render: function Render(args) {
    const [view, setView] = useState<"table" | "raw">("table");
    return (
      <FilePreview
        {...args}
        viewBar={
          <FilterTabs
            aria-label="View"
            value={view}
            onChange={setView}
            options={[
              { value: "table", label: "Table" },
              { value: "raw", label: "Text" },
            ]}
          />
        }
      >
        {view === "table" ? body : <pre className="type-code-block text-soft">{["db,p50_ms,p99_ms,ram,notes", ...DATA.map((r) => r.join(","))].join("\n")}</pre>}
      </FilePreview>
    );
  },
};

const picture = <img src={CHART} alt="Flame chart after the change" className="max-h-full max-w-full object-contain" />;

/** A picture has the whole stage. */
export const Picture: Story = { args: { name: "flame-after.png", stage: "fit", children: picture } };

/** Details are closed until they are asked for. */
export const Details: Story = {
  args: { name: "flame-after.png", stage: "fit", children: picture },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await expect(page.queryByRole("complementary", { name: "Details" })).toBeNull();
    await userEvent.click(page.getByRole("button", { name: "Details" }));
    await expect(page.getByRole("complementary", { name: "Details" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Details" })).toHaveAttribute("aria-expanded", "true");
  },
};

/** Nothing here can draw it: it still opens, and says what to do. */
export const NoPreview: Story = {
  args: {
    name: "q3-vendor-spend.xlsx",
    stage: "fit",
    children: (
      <FilePreviewNote
        title="No preview for this type"
        message="Download it to open it in another app."
        action={
          <Button variant="primary" icon="download">
            Download
          </Button>
        }
      />
    ),
  },
};

/** The file is gone: there is nothing to download either. */
export const Missing: Story = {
  args: {
    name: "report.pdf",
    stage: "fit",
    onDownload: undefined,
    onOpenInTab: undefined,
    children: <FilePreviewNote icon="alert" title="This file is missing" message="It was moved or deleted outside Vizier." />,
  },
};

/** On a phone the step buttons are in the bottom corners and the details cover the file. */
export const Phone: Story = {
  args: { name: "a-long-name-for-a-chart-of-vendor-spend.png", stage: "fit", children: picture },
  decorators: [(Story) => <div className="h-full w-375">{Story()}</div>],
};

/** As it opens: nearly the whole window, closed by Escape, by × and by a press outside. */
export const InModal: Story = {
  args: { name: "flame-after.png", stage: "fit", children: picture, onClose: fn() },
  decorators: [(Story) => <div className="size-full">{Story()}</div>],
  parameters: { layout: "fullscreen" },
  render: function Render(args) {
    const [open, setOpen] = useState(true);
    const close = () => {
      args.onClose();
      setOpen(false);
    };
    return (
      <>
        <div className="p-24">
          <Button onClick={() => setOpen(true)}>Open the preview</Button>
        </div>
        <Modal open={open} fill label={`Preview of ${args.name}`} onClose={close}>
          <FilePreview {...args} onClose={close} />
        </Modal>
      </>
    );
  },
};

/** In the conversation: compact. */
export const Inline: Story = {
  args: { look: "inline", meta: "4 KB · from Archivist · 14:02", details: undefined },
  decorators: [(Story) => <div className="w-400">{Story()}</div>],
};

/** Made here, so a story has a real picture of a known size without a file. */
const scene = (width: number, height: number, sky: [string, string], land: string) =>
  `data:image/svg+xml,${encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 800 500" preserveAspectRatio="xMidYMid slice"><defs><linearGradient id="a" x2="0" y2="1"><stop stop-color="${sky[0]}"/><stop offset="1" stop-color="${sky[1]}"/></linearGradient></defs><rect width="800" height="500" fill="url(#a)"/><circle cx="545" cy="265" r="52" fill="cornsilk"/><path d="M0 320 130 235 250 300 390 205 520 310 660 240 800 315V500H0z" fill="${land}"/></svg>`,
  )}`;
const SCENES = [
  { name: "cover.png", src: scene(1600, 1000, ["midnightblue", "sandybrown"], "mediumvioletred") },
  { name: "phone-screen.png", src: scene(780, 1560, ["darkslategray", "mediumaquamarine"], "darkgreen") },
  { name: "small-logo.png", src: scene(220, 220, ["gold", "orange"], "black") },
  { name: "white-page.png", src: scene(1600, 1000, ["white", "white"], "whitesmoke") },
];

function Album({ start = 0, open = false, ...args }: Partial<ComponentProps<typeof FilePreview>> & { start?: number; open?: boolean }) {
  const [i, setI] = useState(start);
  const all = [...SCENES, { name: "meeting.m4a", src: undefined }];
  const file = all[i];
  return (
    <Modal open sheet label={`Preview of ${file.name}`} onClose={() => {}}>
      <FilePreview
        look="fitted"
        name={file.name}
        meta="1.2 MB"
        picture={file.src ? { src: file.src, placeholder: file.src } : undefined}
        files={all.map((f, n) => ({ ...f, current: n === i, onSelect: () => setI(n) }))}
        onPrevious={i > 0 ? () => setI(i - 1) : undefined}
        onNext={i < all.length - 1 ? () => setI(i + 1) : undefined}
        action={<Button>Promote</Button>}
        details={details}
        defaultDetailsOpen={open}
        onReply={() => {}}
        onDownload={() => {}}
        onOpenInTab={() => {}}
        onClose={() => {}}
        {...args}
      >
        <FilePreviewNote title="No preview for this type" message="Download it to open it in another app." />
      </FilePreview>
    </Modal>
  );
}

/** A picture to its edges, up to the window, over a bar it lights; the other files are in the strip. */
export const FittedPicture: Story = { render: () => <Album /> };

/** Pressed, it shows at its own size, and is dragged or scrolled. */
export const FittedZoomed: Story = {
  render: () => <Album />,
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    const zoom = await page.findByRole("button", { name: "Actual size" });
    await waitFor(() => expect(zoom).toHaveTextContent(/^\d+%$/));
    await userEvent.click(zoom);
    const stage = await page.findByRole("region", { name: "cover.png at its actual size" });
    await expect(stage.scrollWidth).toBe(1600);
    await expect(zoom).toHaveTextContent("100%");
    await userEvent.click(zoom);
    await expect(page.queryByRole("region", { name: /actual size/ })).toBeNull();
    await userEvent.click(zoom);
  },
};

/** Narrower than its bar: its own light fills the sides. */
export const FittedTall: Story = { render: () => <Album start={1} /> };

/** Never drawn larger than it is, so there is no zoom. */
export const FittedSmall: Story = {
  render: () => <Album start={2} />,
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    const picture = page.getByRole("img", { name: "small-logo.png" });
    await waitFor(() => expect(picture.getBoundingClientRect().width).toBeCloseTo(220, 0));
    await expect(page.queryByRole("button", { name: "Actual size" })).toBeNull();
  },
};

/** The name stays readable under a white picture. */
export const FittedWhite: Story = { render: () => <Album start={3} /> };

/** Details are in the menu, and open beside the picture. */
export const FittedDetails: Story = {
  render: () => <Album />,
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await userEvent.click(page.getByRole("button", { name: "More" }));
    await userEvent.click(await page.findByRole("menuitem", { name: "Details" }));
    await expect(await page.findByRole("complementary", { name: "Details" })).toBeVisible();
  },
};

/** Only the small copy is here: it holds the picture's place. */
export const FittedLoading: Story = { render: () => <Album picture={{ placeholder: SCENES[0].src }} /> };

/** Not even that yet. */
export const FittedWaiting: Story = { render: () => <Album picture={{}} /> };

/** A file with nothing to show is a small box. */
export const FittedNote: Story = {
  args: { name: "archive.bin", meta: "2 MB", look: "fitted", children: null, onClose: fn() },
  render: (args) => (
    <Modal open sheet label="Preview of archive.bin" onClose={args.onClose}>
      <FilePreview {...args} onDownload={() => {}}>
        <FilePreviewNote title="No preview for this type" message="Download it to open it in another app." />
      </FilePreview>
    </Modal>
  ),
};

/** A conversation's file, which can be kept as one of the agent's artifacts. */
export const Promote: Story = { args: { details: undefined, action: <Button>Promote</Button> } };

export const PromoteOnAPhone: Story = {
  args: { details: undefined, action: <Button>Promote</Button> },
  decorators: [(Story) => <div className="h-640 w-375 overflow-hidden rounded-xl border border-border">{Story()}</div>],
};
