import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fireEvent, waitFor } from "storybook/test";
import { DropZone } from "./DropZone";

const meta = {
  title: "Components/Actions & inputs/DropZone",
  component: DropZone,
  tags: ["approved"],
  parameters: { vizier: { id: "X19", replaces: null } },
  args: { onFiles: () => {} },
  decorators: [(Story) => <div className="w-271">{Story()}</div>],
} satisfies Meta<typeof DropZone>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Skill editor resources. */
export const Inline: Story = {};

/** The companion island: covers the message box while files are dragged over it. */
export const Overlay: Story = {
  decorators: [(Story) => <div className="relative h-320 w-560 rounded-xl border border-border bg-surface">{Story()}</div>],
  args: { look: "overlay", active: true, hint: "Files, images and audio" },
};

/** Chat and Home: covers the whole panel, so files can be dropped anywhere on it. */
export const Cover: Story = {
  decorators: [
    (Story) => (
      <div className="relative h-480 w-720 max-w-full overflow-hidden rounded-2xl border border-border bg-panel">
        <p className="p-24 type-body text-fg">The timeouts started right after Tuesday's release.</p>
        {Story()}
      </div>
    ),
  ],
  args: { look: "cover", active: true, hint: "Files, images and audio" },
  // Held over the lower left: the dots there light.
  play: async ({ canvasElement }) => {
    const field = canvasElement.querySelector("canvas")!;
    const box = field.getBoundingClientRect();
    const ink = () => {
      const s = window.devicePixelRatio || 1;
      return field.getContext("2d")!.getImageData(80 * s, (box.height - 180) * s, 120 * s, 120 * s).data.reduce((sum, v, i) => (i % 4 === 3 ? sum + v : sum), 0);
    };
    await waitFor(() => expect(ink()).toBeGreaterThan(0));
    const unlit = ink();
    fireEvent.dragOver(field.parentElement!, { clientX: box.left + 140, clientY: box.bottom - 120 });
    await waitFor(() => expect(ink()).toBeGreaterThan(unlit * 1.5));
  },
};
