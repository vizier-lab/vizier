import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fireEvent, fn, screen, userEvent, waitFor } from "storybook/test";
import { Button } from "../Button/Button";
import { AvatarEditor } from "./AvatarEditor";

const PHOTO =
  "data:image/svg+xml;utf8," +
  encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" fill="midnightblue"/><circle cx="43" cy="20" r="9" fill="moccasin"/><path d="M0 42 16 27l13 12 10-8 25 19v14H0z" fill="slategray"/></svg>');

const meta = {
  title: "Components/People/AvatarEditor",
  component: AvatarEditor,
  parameters: { vizier: { id: "X151", replaces: null } },
  args: { open: true, userId: "rina", name: "Rina Hartono", onSave: fn(), onClose: fn() },
  decorators: [(Story) => <div className="min-h-560">{Story()}</div>],
} satisfies Meta<typeof AvatarEditor>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Shuffle, or change one part at a time. What is saved is the face in view. */
export const Drawn: Story = {
  play: async ({ args }) => {
    await userEvent.click(await screen.findByRole("button", { name: "Extras" }));
    await userEvent.click(screen.getByRole("button", { name: "Glasses 2" }));
    await userEvent.click(screen.getByRole("button", { name: "Save avatar" }));
    await expect(args.onSave).toHaveBeenCalledWith(expect.objectContaining({ kind: "drawn", photo: undefined, look: expect.objectContaining({ glasses: "variant02" }) }));
  },
};

export const Photo: Story = { args: { photoSrc: PHOTO } };

/** No photo yet: one is dropped or chosen, then cropped. */
export const NoPhotoYet: Story = {
  play: async () => {
    await userEvent.click(await screen.findByRole("button", { name: "Photo" }));
    await expect(screen.getByRole("button", { name: "Save avatar" })).toBeDisabled();
  },
};

export const Problem: Story = { args: { problem: "That photo is larger than 2 MB. Choose a smaller one." } };

/** Cancel, the corner, Escape and a press outside all leave the avatar as it was. */
export const LeavingChangesNothing: Story = {
  args: { open: false },
  render: function Render(args) {
    const [open, setOpen] = useState(false);
    return (
      <>
        <Button onClick={() => setOpen(true)}>Change avatar</Button>
        <AvatarEditor
          {...args}
          open={open}
          onClose={() => {
            args.onClose();
            setOpen(false);
          }}
        />
      </>
    );
  },
  play: async ({ args }) => {
    const dialog = () => document.querySelector("dialog")!;
    const ways = [
      () => userEvent.click(screen.getByRole("button", { name: "Cancel" })),
      () => userEvent.click(screen.getByRole("button", { name: "Close" })),
      () => fireEvent(dialog(), new Event("cancel", { cancelable: true })),
      () => {
        const around = dialog().querySelector(".overflow-y-auto")!;
        fireEvent.pointerDown(around);
        fireEvent.click(around);
      },
    ];
    for (const [i, leave] of ways.entries()) {
      await userEvent.click(screen.getByRole("button", { name: "Change avatar", hidden: true }));
      await userEvent.click(await screen.findByRole("button", { name: "Shuffle" }));
      await leave();
      await expect(args.onClose).toHaveBeenCalledTimes(i + 1);
      await waitFor(() => expect(dialog().open).toBe(false));
    }
    await expect(args.onSave).not.toHaveBeenCalled();
  },
};
