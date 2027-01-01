import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, userEvent, within } from "storybook/test";
import type { Look } from "../../lib/face";
import { ShuffleFace } from "./ShuffleFace";

const meta = {
  title: "Components/People/ShuffleFace",
  component: ShuffleFace,
  parameters: { vizier: { id: "X150", replaces: null } },
  args: { userId: "bayu", name: "bayu", onShuffle: () => {}, onCustomize: () => {} },
  decorators: [(Story) => <div className="w-400 max-w-full">{Story()}</div>],
} satisfies Meta<typeof ShuffleFace>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Shuffle draws another face; Undo brings back the one before it. */
export const Default: Story = {
  render: function Render(args) {
    const [look, setLook] = useState<Look>();
    const [before, setBefore] = useState<{ look?: Look }>();
    return (
      <ShuffleFace
        {...args}
        look={look}
        onShuffle={(next) => {
          setBefore({ look });
          setLook(next);
        }}
        onUndo={
          before &&
          (() => {
            setLook(before.look);
            setBefore(undefined);
          })
        }
      />
    );
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const face = () => canvasElement.querySelector("[data-person] img")!.getAttribute("src");
    const own = face();
    await userEvent.click(canvas.getByRole("button", { name: "Shuffle" }));
    await expect(face()).not.toBe(own);
    await userEvent.click(canvas.getByRole("button", { name: "Undo shuffle" }));
    await expect(face()).toBe(own);
  },
};
