import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, within } from "storybook/test";
import { Button } from "../Button/Button";
import { FileProgress } from "./FileProgress";

const meta = {
  title: "Components/Agents/FileProgress",
  component: FileProgress,
  parameters: {
    vizier: { id: "X133", replaces: null },
    docs: { description: { component: "The file an import is sending: how much has gone, then that it is being checked, or why it can't be used." } },
  },
  args: { name: "aria.vz", state: "sending", value: 42, amount: "38 MB of 91 MB" },
} satisfies Meta<typeof FileProgress>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Sending: Story = {
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByRole("progressbar", { name: "aria.vz" })).toHaveAttribute("aria-valuenow", "42");
  },
};

/** The desktop app can't tell how much has gone: the size alone. */
export const SizeOnly: Story = { args: { value: undefined, amount: "91 MB" } };

export const Checking: Story = { args: { state: "checking" } };

export const Failed: Story = {
  args: {
    state: "failed",
    reason: "It is damaged, or was changed after it was exported. Nothing was changed.",
    children: (
      <>
        <Button>Choose another file</Button>
        <Button>Try again</Button>
      </>
    ),
  },
};
