import type { Meta, StoryObj } from "@storybook/react-vite";
import { useRef, useState } from "react";
import flame from "../../stories/flame-after.svg";
import { UploadRow, UploadTile } from "../UploadTile";
import { ContextButton, ContextFact, ContextMeter } from "../ContextRing/ContextRing";
import { EffortControl } from "../EffortControl/EffortControl";
import { Picker } from "../Picker/Picker";
import { ProviderLogo } from "../ProviderLogo/ProviderLogo";
import { WorkPanel } from "../WorkPanel/WorkPanel";
import { WorkAsked, WorkFace, WorkRow } from "../WorkRow/WorkRow";
import { VoiceRecorder } from "../VoiceRecorder/VoiceRecorder";
import { SigilProfilesProvider } from "../../lib/SigilProfiles";
import { StateGrid, statePseudo } from "../../stories/StateGrid";
import { RemotePanel } from "../RemotePanel/RemotePanel";
import { Composer, type ComposerProps } from "./Composer";
import { focusMessageField, messageField } from "./MessageField";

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
    docs: { description: { component: "The text on top, with its Markdown styled as it is typed, and the tools in a row under it. Enter sends, Shift+Enter breaks the line. Type / for the skill menu: ↑ ↓ move, Tab completes, Enter runs. Send stays disabled until there is text or an attachment; while the agent works it becomes Stop, and once you type, Send adds the message to the turn in progress (Ctrl+Enter or Cmd+Enter queues it as a new turn instead)." } },
  },
  args: { agentName: "Archivist", value: "", onValueChange: () => {}, onSend: () => {}, onAttach: () => {}, onMic: () => {}, skills: SKILLS, context: CONTEXT },
  decorators: [(Story) => <div className="flex min-h-260 w-720 max-w-full flex-col justify-end">{Story()}</div>],
} satisfies Meta<typeof Composer>;

export default meta;
type Story = StoryObj<typeof meta>;

const MODELS = [
  { name: "Agent default", from: "deepseek-v4.1-flash" },
  { name: "claude-sonnet-5-6", from: "Anthropic" },
  { name: "claude-haiku-5-5", from: "Anthropic" },
];

/** The host's model picker, which hangs from the whole box. */
function Model({ phone }: { phone?: boolean }) {
  const [query, setQuery] = useState("");
  const [model, setModel] = useState("Agent default");
  const box = useRef<HTMLElement | null>(null);
  const [provider, setProvider] = useState("anthropic");
  const [effort, setEffort] = useState("high");
  return (
    <span className="inline-flex min-w-0" ref={(el) => void (box.current = el?.closest<HTMLElement>("[data-composer-box]") ?? null)}>
      <Picker
        label="Model"
        header={phone ? undefined : <ContextMeter used={71000} window={200000} className="border-b border-border" />}
        sheetFact={<ContextFact used={71000} window={200000} />}
        rail={{
          label: "Providers",
          value: provider,
          onChange: setProvider,
          items: ["OpenRouter", "Anthropic", "OpenAI", "Google"].map((name) => ({ id: name.toLowerCase(), label: name, icon: <ProviderLogo provider={name.toLowerCase()} name={name} size="sm" /> })),
        }}
        footer={
          <EffortControl
            segmented={phone}
            levels={["Off", "Low", "Medium", "High"].map((label) => ({ value: label.toLowerCase(), label }))}
            value={effort}
            onChange={setEffort}
            onReset={() => setEffort("high")}
          />
        }
        width={320}
        sheet={phone ? "Model" : undefined}
        align="end"
        anchor={box}
        trigger={<ContextButton model={model} label={model} level={effort[0].toUpperCase() + effort.slice(1)} context={{ used: 71000, window: 200000 }} />}
        search={{ placeholder: "Search models", value: query, onChange: setQuery }}
        sections={[{ items: MODELS.filter((m) => m.name.toLowerCase().includes(query.toLowerCase())) }]}
        itemHeight={40}
        getKey={(m) => m.name}
        renderItem={(m) => (
          <span className="flex flex-1 items-center gap-8 type-ui text-fg">
            {m.name}
            <span className="ml-auto type-small text-faint">{m.from}</span>
          </span>
        )}
        onSelect={(m) => setModel(m.name)}
      />
    </span>
  );
}

/** Try it: type, or type "/". */
export const Default: Story = {
  render: function Render(args) {
    const [v, setV] = useState("");
    const [busy, setBusy] = useState(false);
    return <Composer {...args} beforeSend={<Model />} value={v} onValueChange={setV} busy={busy} onSend={() => { setV(""); setBusy(true); }} onStop={() => setBusy(false)} />;
  },
};

export const StoppedOwner: Story = {
  args: {
    stopped: {
      message: "This model is not allowed for this role.",
      action: <button type="button" className="type-small text-fg underline underline-offset-2">Choose another model</button>,
    },
  },
};

export const StoppedShared: Story = {
  args: {
    stopped: { message: "This model is not allowed for this agent. Ask its owner to choose another." },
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
 * (Cmd+Enter on macOS) queues it as a new turn. With something typed, the row names that key in
 * the model's place; a phone has no such key, and `/queue` does the same there.
 */
export const BusyWithText: Story = {
  render: function Render(args) {
    const [v, setV] = useState("also check the error logs");
    const [sent, setSent] = useState<string | null>(null);
    return (
      <div className="flex flex-col gap-12">
        {sent && <p className="type-small text-muted">Last message: {sent}</p>}
        <Composer
          {...args}
          value={v}
          onValueChange={setV}
          busy
          beforeSend={<Model />}
          onStop={() => {}}
          onSend={(options) => {
            setSent(options?.queue ? "queued as a new turn" : "added to the current turn");
            setV("");
          }}
        />
      </div>
    );
  },
};

const LONG = "Compare the timeouts with the deploys of the last two weeks. Group them by upstream, and tell me which ones started right after a release so we know what to roll back first.";

/** The text grows upward; the tools stay in their row under it. */
export const LongText: Story = {
  render: function Render(args) {
    const [v, setV] = useState(LONG);
    return <Composer {...args} beforeSend={<Model />} value={v} onValueChange={setV} />;
  },
};

const MARKDOWN = `## Release check
Please look at **both failures** in \`ci.yml\`, and the [last run](https://ci.example.com/runs/412):
- the web job, _only on Windows_
- the nightly build, which has failed since ~~Monday~~ Sunday and takes so long that its item runs onto a second row
> exit code 101
\`\`\`sh
just web-check
\`\`\`
Then tell me **what broke**`;

/** Markdown takes its style as it is typed. The marks stay, quietly: the text is sent as it stands. */
export const Markdown: Story = {
  render: function Render(args) {
    const [v, setV] = useState(MARKDOWN);
    return <Composer {...args} value={v} onValueChange={setV} />;
  },
};

/** Work running behind the conversation: a count in the row, opened inside the box or as a sheet. */
function Working({ start = null, live = true, ...args }: ComposerProps & { start?: "list" | "item" | "btw" | null; live?: boolean }) {
  const [open, setOpen] = useState(start);
  const [v, setV] = useState("");
  const close = () => setOpen(null);
  const back = open === "item" ? () => setOpen("list") : undefined;
  const item = () => setOpen("item");
  return (
    <Composer
      {...args}
      value={v}
      onValueChange={setV}
      onSend={() => setV("")}
      beforeSend={<Model phone={args.phone} />}
      work={{ count: 3, word: "running", live, note: live ? undefined : "1 waiting for an answer", open: open === "list" || open === "item", onToggle: () => setOpen(open ? null : "list") }}
      opened={
        open && {
          onClose: close,
          onBack: back,
          persistent: open === "btw",
          content:
            open === "btw" ? (
              <WorkPanel title="/btw" meta="never saved" label="Side chat" onClose={close}>
                <p className="type-ui text-fg">Three, with a two second wait that doubles each time.</p>
              </WorkPanel>
            ) : open === "item" ? (
              <WorkPanel title="Read the gateway logs" face={<WorkFace>1</WorkFace>} meta="1:12" onBack={back} onClose={close}>
                <div className="flex flex-col gap-10">
                  <WorkAsked>Read the gateway logs for the storm window and say where it started.</WorkAsked>
                  <p className="type-ui text-fg">Two clusters so far, both against the billing upstream.</p>
                </div>
              </WorkPanel>
            ) : (
              <WorkPanel title="Running in the background" meta="3" onClose={close}>
                <WorkRow live={live} still={!live} face={<WorkFace>1</WorkFace>} words="Read the gateway logs for timeouts" status={live ? undefined : "waiting for Archivist"} time="1:12" onClick={item} />
                <WorkRow live face={<WorkFace>2</WorkFace>} words="Check the retry settings against staging" time="0:48" onClick={item} />
                <WorkRow live words="Count failed requests per hour" time="0:31" onClick={item} />
              </WorkPanel>
            ),
        }
      }
    />
  );
}

const tallBox: Story["decorators"] = [(Story) => <div className="flex h-480 w-720 flex-col justify-end">{Story()}</div>];
const phoneBox: Story["decorators"] = [(Story) => <div className="flex h-480 w-375 max-w-full flex-col justify-end">{Story()}</div>];

export const WorkRunning: Story = { decorators: tallBox, render: (args) => <Working {...args} /> };

/** A subagent waits for its agent's answer: the ring is still. */
export const WorkAsking: Story = { decorators: tallBox, render: (args) => <Working {...args} live={false} /> };

export const WorkOpen: Story = { decorators: tallBox, render: (args) => <Working {...args} start="list" /> };

export const WorkItemOpen: Story = { decorators: tallBox, render: (args) => <Working {...args} start="item" /> };

/** A side question stays open while you write. */
export const SideQuestion: Story = { decorators: tallBox, render: (args) => <Working {...args} start="btw" /> };

/** Short words, and what opens is a sheet at the foot of the screen. */
export const Phone: Story = { decorators: phoneBox, render: (args) => <Working {...args} phone /> };

/** The skill menu, filtering as you type. */
export const SkillsOpen: Story = { args: { value: "/co" } };

const files = (n: number) => (n === 1 ? "1 file" : `${n} files`);

export const WithFiles: Story = {
  args: {
    value: "Here is everything from the site visit.",
    attachments: (
      <UploadRow label={files(2)}>
        <UploadTile name="site-north.jpg" picture={flame} amount="4.8 MB" onRemove={() => {}} />
        <UploadTile name="walkthrough.mp4" kind="video" amount="212 MB" onRemove={() => {}} />
      </UploadRow>
    ),
  },
};

const sending = {
  value: "Here is everything from the site visit.",
  uploading: true,
  sending: { files: 2, amount: "96.4 of 222 MB", onCancel: () => {} },
  attachments: (
    <UploadRow label={files(3)}>
      <UploadTile name="site-north.jpg" picture={flame} state="sent" onRemove={() => {}} />
      <UploadTile name="site-gate.jpg" picture={flame} state="saving" onRemove={() => {}} />
      <UploadTile name="walkthrough.mp4" kind="video" state="sending" amount="86.5 of 212 MB" progress={0.41} onRemove={() => {}} />
    </UploadRow>
  ),
};

/**
 * The files are on their way: each tile shows its own, the line beside the plus all of them, and
 * Send waits, so a second send can't go out with the same files.
 */
export const Sending: Story = {
  args: { ...sending, beforeSend: <Model /> },
  play: async ({ canvasElement }) => {
    const send = canvasElement.querySelector<HTMLButtonElement>('button[aria-label="Uploading"]');
    if (!send) throw new Error("the send button is not showing the upload");
    if (!send.disabled) throw new Error("the send button can still be pressed");
    if (canvasElement.querySelectorAll('[role="progressbar"]').length !== 2) {
      throw new Error("the tiles are not showing the uploads");
    }
  },
};

/** The model's name makes way while files are on their way. */
export const SendingOnAPhone: Story = { decorators: phoneBox, args: { ...sending, phone: true, beforeSend: <Model phone /> } };

/** One file did not arrive, so nothing was sent: the text and the files stay, and Send tries again. */
export const Held: Story = {
  args: {
    value: "Here is everything from the site visit.",
    held: "Message not sent. Press Send to try again, or remove the file.",
    beforeSend: <Model />,
    attachments: (
      <UploadRow label={files(2)} held>
        <UploadTile name="site-north.jpg" picture={flame} state="sent" onRemove={() => {}} />
        <UploadTile name="walkthrough.mp4" kind="video" state="failed" reason="Connection dropped" onRemove={() => {}} />
      </UploadRow>
    ),
  },
};

/** Many files stay on one line, which fades where there is more; a failed one comes into view. */
export const TwelveFiles: Story = {
  args: {
    ...Held.args,
    attachments: (
      <UploadRow label={files(12)} held>
        {Array.from({ length: 12 }, (_, i) => (
          <UploadTile
            key={i}
            name={`site-${String(i + 1).padStart(2, "0")}.jpg`}
            picture={flame}
            state={i === 7 ? "failed" : "sent"}
            reason="Connection dropped"
            onRemove={() => {}}
          />
        ))}
      </UploadRow>
    ),
  },
};

const inPurple: NonNullable<Story["decorators"]> = [
  (Story) => <SigilProfilesProvider profiles={{ archivist: { color: "purple" } }}>{Story()}</SigilProfilesProvider>,
];

/** While the agent works a comet circles the box, focused or not. A plain agent's is ink. */
export const LightWhileWorking: Story = { args: { busy: true } };

/** The light, Send and an active companion button take the agent's color. */
export const LightInAgentColor: Story = {
  args: { agentId: "archivist", busy: true, companion: { on: true, onToggle: () => {} } },
  decorators: inPurple,
};

/** Focused: a solid edge in the agent's color, emerald for a plain agent. */
export const Focused: Story = {
  args: { agentId: "archivist", value: "" },
  decorators: inPurple,
  play: async ({ canvasElement }) => {
    if (!messageField(canvasElement)) throw new Error("the composer has no text field");
    focusMessageField(canvasElement);
  },
};

/** Recording: discard, stop to listen first, or send at once. */
export const VoiceRecording: Story = {
  args: { recording: true, voice: <VoiceRecorder mode="recording" elapsed={7} onDiscard={() => {}} onStop={() => {}} /> },
};

/** Recorded: listen back, then send or discard. */
export const VoiceRecorded: Story = {
  args: { voice: <VoiceRecorder mode="recorded" elapsed={12} onDiscard={() => {}} /> },
};

/** Asked for behind the plus, a spoken reply shows in the row while it is on. */
export const SpokenReply: Story = {
  render: function Render(args) {
    const [v, setV] = useState("");
    const [on, onChange] = useState(true);
    return <Composer {...args} value={v} onValueChange={setV} spoken={{ on, onChange }} />;
  },
};

/** In the desktop app: the companion button, live-colored while the chat is in the island. */
export const Companion: Story = {
  render: function Render(args) {
    const [v, setV] = useState("");
    const [on, setOn] = useState(true);
    return <Composer {...args} value={v} onValueChange={setV} companion={{ on, onToggle: () => setOn(!on) }} />;
  },
};

/** With longer text the companion button stays in the row under it, beside the plus. */
export const CompanionLongText: Story = {
  args: {
    value: "Compare the timeouts with the deploys of the last two weeks. Group them by upstream, and tell me which ones started right after a release so we know what to roll back first.",
    companion: { on: false, onToggle: () => {} },
  },
};

/** In the desktop app: the remote mode button beside the companion's, with what it opens. */
export const Remote: Story = {
  decorators: [(Story) => <div className="flex min-h-400 flex-col justify-end">{Story()}</div>],
  render: function Render(args) {
    const [v, setV] = useState("");
    const [on, setOn] = useState(false);
    const [open, setOpen] = useState(true);
    const close = () => setOpen(false);
    return (
      <Composer
        {...args}
        value={v}
        onValueChange={setV}
        companion={{ on: false, onToggle: () => {} }}
        remote={{
          on,
          open,
          onToggle: () => setOpen(!open),
          onClose: close,
          panel: (
            <RemotePanel
              on={on}
              tools={[
                { label: "Web browser", remote: true },
                { label: "Companion", remote: false },
              ]}
              onTurnOn={() => setOn(true)}
              onTurnOff={() => setOn(false)}
              onClose={close}
            />
          ),
        }}
      />
    );
  },
};

/** On, with the panel closed: the button is live-colored. */
export const RemoteOn: Story = {
  args: {
    companion: { on: false, onToggle: () => {} },
    remote: { on: true, open: false, onToggle: () => {}, onClose: () => {}, panel: null },
  },
};

/** An agent without Speech-to-Text: only files behind the plus. */
export const WithoutMic: Story = { args: { mic: false } };

/** The agent can't take messages right now. */
export const AgentUnavailable: Story = { args: { disabledReason: "Archivist can't answer until it restarts" } };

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
    },
  },
  decorators: [(Story) => <div className="flex h-240 w-720 max-w-full items-end *:w-full">{Story()}</div>],
};

/** A browser, for an agent that listens and speaks on the person's computer: the voice button and the plus menu's choices stay, faint. */
export const AppOnly: Story = { args: { mic: false, onTalk: () => {}, appOnly: { mic: true, spoken: true, talk: true } } };
