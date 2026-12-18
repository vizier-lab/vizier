import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, userEvent, within } from "storybook/test";
import { Button } from "../Button/Button";
import { Dialog } from "../Dialog/Dialog";
import { EntryList } from "../EntryList/EntryList";
import { Notice } from "../Notice/Notice";
import { SettingsSection } from "../SettingsSection/SettingsSection";
import { CleanupCounts, CleanupKindRow } from "./CleanupSettings";

const meta = {
  title: "Components/Integrations & settings/CleanupSettings",
  component: CleanupKindRow,
  parameters: {
    vizier: { id: "X119", replaces: null },
    docs: {
      description: {
        component:
          "Settings › Cleanup: the two cleanups, each a switch with its period in days and when it runs next, and the counts a run removed or would remove. On a server the rows are read-only, since the config file sets them.",
      },
    },
  },
  args: {
    name: "Delete old conversations",
    detail: "Quiet chats go; Discord, Telegram and other channels lose older messages",
    days: 90,
    daysLabel: "Delete after",
  },
  decorators: [(Story) => <div className="w-640 max-w-full px-8">{Story()}</div>],
} satisfies Meta<typeof CleanupKindRow>;

export default meta;
type Story = StoryObj<typeof meta>;

function Editable({ start, saved }: { start: number | null; saved: number | null }) {
  const [days, setDays] = useState<number | null>(start);
  const [draft, setDraft] = useState(String(start ?? 90));
  const changed = days !== saved || (days !== null && Number(draft) !== saved);
  return (
    <EntryList aria-label="Automatic">
      <CleanupKindRow
        name="Delete old conversations"
        detail="Quiet chats go; Discord, Telegram and other channels lose older messages"
        days={days}
        daysLabel="Delete after"
        draft={draft}
        invalid={days !== null && !(Number(draft) >= 1 && Number(draft) <= 3650 && Number.isInteger(Number(draft)))}
        onChange={({ on, draft }) => {
          setDays(on ? Number(draft) || 90 : null);
          setDraft(draft || "90");
        }}
        foot={
          changed ? (
            <>
              Nothing is deleted today. First run on <b>18 March 2027</b> once you save.
            </>
          ) : (
            <>
              Next run on <b>2 February 2027</b>
            </>
          )
        }
      />
    </EntryList>
  );
}

/** The desktop app: on, with its next run. */
export const On: Story = { render: () => <Editable start={90} saved={90} /> };

/** Off: the days field shows only while the switch is on. */
export const Off: Story = {
  render: () => <Editable start={null} saved={null} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(canvas.queryByLabelText("Delete after")).toBeNull();
    await userEvent.click(canvas.getByRole("switch", { name: "Delete old conversations" }));
    await expect(canvas.getByLabelText("Delete after")).toBeInTheDocument();
    await expect(canvas.getByText(/Nothing is deleted today/)).toBeInTheDocument();
  },
};

/** A server: what the config file says, read-only. */
export const SetByTheServer: Story = {
  render: () => (
    <SettingsSection title="Automatic" description="Runs every period, starting one full period after it’s turned on.">
      <Notice tone="info" title="Set by the server’s configuration file">
        Under <code className="type-mono-sm">vizier.cleanup</code>. Change it there and restart.
      </Notice>
      <EntryList aria-label="Automatic">
        <CleanupKindRow name="Delete old conversations" detail="Quiet chats go; channels lose older messages" days={90} daysLabel="Delete after" />
        <CleanupKindRow name="Remove old files" detail="From quiet chats, keeping the messages" days={null} daysLabel="Remove after" />
      </EntryList>
      <p className="type-small text-muted">Next run: conversations on 2 February 2027.</p>
    </SettingsSection>
  ),
};

/** The last run, with its skips folded away. */
export const LastRun: Story = {
  render: () => (
    <CleanupCounts
      aria-label="Last run"
      conversations={12}
      messages={3402}
      channels={2}
      filesCleared={40}
      files={118}
      filesDetail="2.3 GB freed"
      skipped={[
        { reason: "A reply was still running", count: 2 },
        { reason: "Learning hadn’t run yet", count: 1 },
      ]}
      errors={0}
    />
  ),
};

/** "Clean up now": what it would remove, before anything goes. */
export const Preview: Story = {
  render: () => {
    const [open, setOpen] = useState(true);
    return (
      <>
        <Button icon="broom" onClick={() => setOpen(true)}>
          Clean up now…
        </Button>
        <Dialog open={open} tone="danger" title="Clean up now" confirmLabel="Delete" onConfirm={() => setOpen(false)} onCancel={() => setOpen(false)}>
          <p className="type-body text-fg">This removes, for good:</p>
          <CleanupCounts aria-label="Would remove" conversations={21} messages={1333} channels={2} filesCleared={94} files={279} filesDetail="7 of them never sent" />
          <p className="type-body text-fg">
            About <b>5.1 GB</b> freed. Chats with a reply running, or learning still to do, are left for next time.
          </p>
        </Dialog>
      </>
    );
  },
};

/** After a run from the page. */
export const Result: Story = {
  render: () => (
    <CleanupCounts aria-label="Cleaned up" conversations={20} filesCleared={94} files={279} skipped={[{ reason: "A reply was still running", count: 1 }]} errors={0} />
  ),
};
