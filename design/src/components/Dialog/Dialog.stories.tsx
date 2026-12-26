import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { Button } from "../Button/Button";
import { ServerIdentity } from "../ServerIdentity/ServerIdentity";
import { TextField } from "../TextField/TextField";
import { Dialog, DialogPanel } from "./Dialog";

const meta = {
  title: "Components/Feedback/Dialog",
  component: DialogPanel,
  tags: ["approved"],
  parameters: { vizier: { id: "D28", replaces: "webui/app/components/providers/DeleteWarning.tsx" } },
  args: {
    title: "Restart Archivist?",
    message: "Its running turn stops and queued messages run after it starts again.",
    confirmLabel: "Restart",
    confirmIcon: "refresh",
    onConfirm: () => {},
    onCancel: () => {},
  },
} satisfies Meta<typeof DialogPanel>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** Danger, with type-to-confirm: the delete button enables once "scribe" is typed. */
export const Danger: Story = {
  args: {
    tone: "danger",
    title: "Delete Scribe?",
    message: "Its memory (2 bundles, 31 documents), 3 tasks, 12 sessions and its Telegram connection are deleted. This can't be undone.",
    confirmWord: "scribe",
    confirmLabel: "Delete Scribe",
    confirmIcon: "trash",
  },
};

/** The confirm waits for something (a name typed, facts still loading). */
export const ConfirmDisabled: Story = {
  args: { title: "New bundle", message: "A separate set of memory documents for this agent.", confirmLabel: "Create bundle", confirmIcon: "plus", confirmDisabled: true },
};

/** The confirmed work is running: the confirm shows the loader and can't be pressed twice. */
export const ConfirmLoading: Story = {
  args: { title: "New bundle", message: "A separate set of memory documents for this agent.", confirmLabel: "Creating…", confirmLoading: true },
};

/** The real modal: opens over a scrim, traps focus, Esc cancels. */
export const Modal: Story = {
  render: function Render(args) {
    const [open, setOpen] = useState(false);
    return (
      <>
        <Button onClick={() => setOpen(true)}>Restart Archivist</Button>
        <Dialog {...args} open={open} onCancel={() => setOpen(false)} onConfirm={() => setOpen(false)} />
      </>
    );
  },
};

/**
 * The dialog as it actually appears. A native dialog is sized by the browser
 * (fit-content), so this story fails if the dialog and its panel ever lose
 * their size again.
 */
export const Open: Story = {
  render: function Render(args) {
    return <Dialog {...args} open onCancel={() => {}} onConfirm={() => {}} />;
  },
  play: async ({ canvasElement }) => {
    const dialog = canvasElement.querySelector("dialog");
    if (!dialog) throw new Error("no dialog");
    const box = dialog.getBoundingClientRect();
    if (box.width < 200 || box.height < 200) {
      throw new Error(`the dialog has no size: ${box.width}x${box.height}`);
    }
    const panel = dialog.querySelector("h2")?.closest(".shadow-dialog")?.getBoundingClientRect();
    if (!panel || panel.width < 100 || panel.height < 40) {
      throw new Error("the dialog panel is not showing");
    }
  },
};

/** The desktop app's Add an account: the address first; the current account stays until sign-in succeeds. */
export const AddAccount: Story = {
  args: {
    title: "Add an account",
    message: undefined,
    confirmLabel: "",
    size: "form",
    children: (
      <div className="flex flex-col gap-16">
        <TextField label="Server address" mono placeholder="vizier.example.com" helper="The address you open Vizier at in a browser." />
        <p className="type-small text-muted">You stay on <b className="text-fg">This computer</b> until you’re signed in.</p>
        <div className="flex justify-end gap-8">
          <Button>Cancel</Button>
          <Button variant="primary">Continue</Button>
        </div>
      </div>
    ),
  },
};

/** Picking a signed-out account: only the password, for the person the account already is. */
export const SignInAgain: Story = {
  args: {
    title: "Sign in to team",
    message: undefined,
    confirmLabel: "",
    size: "form",
    children: (
      <div className="flex flex-col gap-16">
        <ServerIdentity host="team" detail="sam@team.example.com" />
        <p className="type-ui-para text-muted">Your session on this server ended. Sign in again to open it.</p>
        <TextField label="Password" type="password" placeholder="Enter your password" />
        <div className="flex justify-end gap-8">
          <Button>Cancel</Button>
          <Button variant="primary">Sign in</Button>
        </div>
      </div>
    ),
  },
};
