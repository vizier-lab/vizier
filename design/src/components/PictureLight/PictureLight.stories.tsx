import type { Meta, StoryObj } from "@storybook/react-vite";
import { PictureLight } from "./PictureLight";

// Placeholder pictures, bundled so the catalogue works offline.
import AFTER from "../../stories/flame-after.svg?url";
import BEFORE from "../../stories/flame-before.svg?url";

const meta = {
  title: "Components/Chat/PictureLight",
  component: PictureLight,
  tags: ["approved"],
  parameters: { vizier: { id: "X142", replaces: null } },
  args: { bar: "under", pictures: [{ src: AFTER }] },
  decorators: [
    (Story) => (
      <div className="relative isolate flex h-44 w-396 items-center overflow-hidden rounded-xl border border-border-strong surface-lifted px-14">
        {Story()}
        <span className="type-ui-medium text-fg">cover.svg</span>
      </div>
    ),
  ],
} satisfies Meta<typeof PictureLight>;

export default meta;
type Story = StoryObj<typeof meta>;

/** A bar under a picture. */
export const Under: Story = {};

/** A bar above what it names, as a browser's address is. */
export const Above: Story = { args: { bar: "above" } };

/** Under several pictures, each lights its own part. */
export const Several: Story = { args: { pictures: [{ src: AFTER, share: 2 }, { src: BEFORE }] } };

/** What it frames gives no color: only the dots. */
export const Neutral: Story = { args: { bar: "above", pictures: [] } };
