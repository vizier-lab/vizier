import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { Attachment } from "../Attachment/Attachment";
import { Icon } from "../../icons/Icon";
import { Tooltip } from "../Tooltip/Tooltip";
import { VoiceRecorder } from "../VoiceRecorder/VoiceRecorder";
import { StateGrid, statePseudo } from "../../stories/StateGrid";
import { cx } from "../../lib/cx";
import { Composer } from "./Composer";

const SKILLS = [
  { name: "code-review", description: "Review a diff for bugs, then for clarity" },
  { name: "compare-tables", description: "Turn benchmark output into a table" },
  { name: "checkpoint", description: "Save checkpoint with handover" },
];

const CONTEXT = { used: 156000, window: 200000, detail: "claude-sonnet-5-5 · checkpoints automatically" };

const meta = {
  title: "Components/Chat/Composer",
  component: Composer,
  tags: ["approved"],
  parameters: {
    vizier: { id: "D46", replaces: null },
    docs: { description: { component: "Enter sends, Shift+Enter breaks the line. Type / for the skill menu: ↑ ↓ move, Tab completes, Enter runs. Send stays disabled until there is text or an attachment; while the agent works it becomes Stop, and once you type, Send adds the message to the turn in progress (Ctrl+Enter or Cmd+Enter queues it as a new turn instead)." } },
  },
  args: { agentName: "Archivist", value: "", onValueChange: () => {}, onSend: () => {}, skills: SKILLS, context: CONTEXT },
  decorators: [(Story) => <div className="flex min-h-260 w-720 flex-col justify-end">{Story()}</div>],
} satisfies Meta<typeof Composer>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Try it: type, or type "/". */
export const Default: Story = {
  render: function Render(args) {
    const [v, setV] = useState("");
    const [busy, setBusy] = useState(false);
    return <Composer {...args} value={v} onValueChange={setV} busy={busy} onSend={() => { setV(""); setBusy(true); }} onStop={() => setBusy(false)} />;
  },
};

export const States: Story = {
  tags: ["!autodocs"],
  parameters: statePseudo,
  decorators: [(Story) => <div className="w-720">{Story()}</div>],
  render: (args) => {
    const c = (p: Partial<React.ComponentProps<typeof Composer>> = {}) => (
      <div className="w-640">
        <Composer {...args} skills={[]} {...p} />
      </div>
    );
    return (
      <StateGrid
        rows={[
          { cells: [{ label: "Idle", node: c() }] },
          { cells: [{ label: "Busy", node: c({ busy: true, onStop: () => {} }) }] },
          { cells: [{ label: "Focus", pseudo: "focus-within", node: c() }] },
          { cells: [{ label: "Filled", node: c({ value: "Compare LanceDB and sqlite-vec on our bench, then summarise" }) }] },
          { cells: [{ label: "Recording", node: c({ recording: true }) }] },
          { cells: [{ label: "Disabled", node: c({ disabledReason: "Reconnecting… you can send once the connection is back" }) }] },
        ]}
      />
    );
  },
};

/**
 * While the agent works: Enter adds the message to the turn in progress, Ctrl+Enter
 * (Cmd+Enter on macOS) queues it as a new turn. The host shows the keys under the box, idle and
 * busy; there is no hint on a phone, where `/queue` does the same.
 */
export const BusyWithHint: Story = {
  render: function Render(args) {
    const [v, setV] = useState("also check the error logs");
    const [sent, setSent] = useState<string | null>(null);
    return (
      <div className="flex flex-col gap-12">
        <Composer
          {...args}
          value={v}
          onValueChange={setV}
          busy
          onStop={() => {}}
          onSend={(options) => {
            setSent(options?.queue ? "queued as a new turn" : "added to the current turn");
            setV("");
          }}
          hint="Enter to add to this reply · Ctrl+Enter to send once it's done"
        />
        {sent && <p className="type-small text-muted">Last message: {sent}</p>}
      </div>
    );
  },
};

/**
 * A host's quiet control at the right of the line under the box (the chat's model picker), beside
 * the keys hint, idle and busy.
 */
export const WithFootControl: Story = {
  render: (args) => {
    const model = <span className="truncate px-6 type-mono-xs text-muted">openrouter/deepseek/deepseek-v4.1-flash ⌄</span>;
    return (
      <div className="flex flex-col gap-24">
        <Composer {...args} hint="Enter to send · Shift+Enter for a new line" footTrailing={model} />
        <Composer {...args} busy onStop={() => {}} hint="Enter to add to this reply · Ctrl+Enter to send once it's done" footTrailing={model} />
      </div>
    );
  },
};

/** The skill menu, filtering as you type. */
export const SkillsOpen: Story = { args: { value: "/co" } };

export const WithAttachments: Story = {
  args: {
    value: "What changed between these two runs?",
    attachments: (
      <>
        <Attachment name="bench-old.csv" detail="12 KB" onRemove={() => {}} />
        <Attachment name="bench-new.csv" detail="9 KB" onRemove={() => {}} />
        <Attachment name="flame.png" detail="88 KB" onRemove={() => {}} />
      </>
    ),
  },
};

/**
 * An attachment is on its way: the chip shows the upload, and Send waits for it in place of its
 * icon, so a second send can't go out with the same files.
 */
export const Uploading: Story = {
  args: {
    value: "here is the diagram",
    uploading: true,
    attachments: (
      <Attachment name="diagram.png" state="uploading" detail="88 KB" onRemove={() => {}} />
    ),
  },
  play: async ({ canvasElement }) => {
    const send = canvasElement.querySelector<HTMLButtonElement>('button[aria-label="Uploading"]');
    if (!send) throw new Error("the send button is not showing the upload");
    if (!send.disabled) throw new Error("the send button can still be pressed");
    if (!canvasElement.querySelector('[role="status"]')) {
      throw new Error("the chip is not showing the upload");
    }
  },
};

/** A new, empty conversation: a comet circles the idle composer, inviting a first message. */
export const Inviting: Story = { args: { value: "", inviting: true } };

/** Focused: the inviting comet gives way to a solid emerald border. */
export const Focused: Story = {
  args: { value: "", inviting: true },
  play: async ({ canvasElement }) => {
    const field = canvasElement.querySelector<HTMLTextAreaElement>("textarea");
    if (!field) throw new Error("the composer has no text field");
    field.focus();
  },
};

/** Recorded: listen back, then send or discard. */
export const VoiceRecorded: Story = {
  args: { voice: <VoiceRecorder mode="recorded" elapsed={12} onDiscard={() => {}} /> },
};

/**
 * The spoken-reply toggle follows the mic, before the context ring that ends the left group. It is
 * the host's own control, passed through `afterTools`.
 */
export const WithToggles: Story = {
  render: function Render(args) {
    const [v, setV] = useState("");
    const [spoken, setSpoken] = useState(true);
    return (
      <Composer
        {...args}
        value={v}
        onValueChange={setV}
        afterTools={
          <Tooltip label="Ask for a spoken reply">
            <button
              type="button"
              aria-label="Ask for a spoken reply"
              aria-pressed={spoken}
              onClick={() => setSpoken((s) => !s)}
              className={cx(
                "flex size-28 items-center justify-center rounded-sm hover:bg-raised",
                spoken ? "text-live hover:text-live" : "text-muted hover:text-fg",
              )}
            >
              <Icon name="volume-2" />
            </button>
          </Tooltip>
        }
      />
    );
  },
};

/** The agent can't take messages right now. */
/** An agent without Speech-to-Text: no mic, the rest of the tools stay put. */
export const WithoutMic: Story = { args: { mic: false } };

export const AgentUnavailable: Story = { args: { disabledReason: "Archivist can't answer until it restarts" } };

/** Mobile: the token count as text. */
export const MobileTokens: Story = { args: { context: undefined, tokenText: "21k / 200k" }, decorators: [(Story) => <div className="w-375">{Story()}</div>] };

/** Typing "[[" opens the link menu; ↑↓ move, Tab or Enter insert, Esc closes. */
export const LinkingAnEntity: Story = {
  args: {
    value: "Use [[sum",
    suggest: {
      label: "Links",
      query: "sum",
      items: [
        { kind: "skill", name: "summarize", note: "skill · agent" },
        { kind: "artifact", name: "summary-q4", note: "artifact" },
      ],
      onPick: () => {},
      onDismiss: () => {},
      footer: "↑↓ to move · Tab or Enter to insert · Esc to close",
    },
  },
  decorators: [(Story) => <div className="flex h-240 items-end">{Story()}</div>],
};
