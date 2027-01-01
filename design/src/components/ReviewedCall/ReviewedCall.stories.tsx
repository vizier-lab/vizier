import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, within } from "storybook/test";
import { ReviewedCall } from "./ReviewedCall";

const meta = {
  title: "Components/Projects/ReviewedCall",
  component: ReviewedCall,
  parameters: { vizier: { id: "D98", replaces: null } },
  args: { target: "npm install howler", outcome: "allowed", reason: "Sound effects need an audio library. This one comes from the public registry." },
  decorators: [(Story) => <div className="max-w-560 p-20">{Story()}</div>],
} satisfies Meta<typeof ReviewedCall>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Reviewed: Story = {};

export const OnYourWords: Story = { args: { target: "git push origin sound-effects", reason: "The branch goes to its own remote.", askedIn: "Push it when the tests pass.", defaultOpen: true } };

export const TurnedBack: Story = {
  args: { target: "git reset --hard origin/main", outcome: "refused", reason: "This would throw away changes in 4 files that are not committed. You asked for a fix, not to start over.", onAllow: fn(), defaultOpen: true },
  play: async ({ canvasElement, args }) => {
    await userEvent.click(within(canvasElement).getByRole("button", { name: "Allow once" }));
    await expect(args.onAllow).toHaveBeenCalledOnce();
  },
};

export const AllowedOnce: Story = { args: { target: "git reset --hard origin/main", outcome: "overruled", reason: "This would throw away changes in 4 files that are not committed.", defaultOpen: true } };
