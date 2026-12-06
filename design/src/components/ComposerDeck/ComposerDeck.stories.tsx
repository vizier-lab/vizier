import type { Meta, StoryObj } from "@storybook/react-vite";
import { useEffect, useState, type ReactNode } from "react";
import { Composer } from "../Composer/Composer";
import { StatusPanel } from "../StatusStrip/StatusPanel";
import type { StatusStripItem, StatusStripItemId } from "../StatusStrip/StatusStrip";
import { CallRow, type CallState } from "../CallRow/CallRow";
import { ContextRing } from "../ContextRing/ContextRing";
import { ComposerDeck, type ComposerDeckAside } from "./ComposerDeck";

const items: StatusStripItem[] = [
  { id: "work", icon: "briefcase", label: "background work running", count: 2, busy: true },
  { id: "subagents", icon: "agent", label: "subagents at work", count: 0 },
  { id: "files", icon: "attach", label: "session files", count: 3 },
];

const rows: Record<string, string[]> = {
  work: ["Draft the incident follow-up · running · 0:42", "Re-index ops runbooks · running · 2:10", "Summarise webhook storm logs · done"],
  subagents: [],
  files: ["incident-report.pdf", "timeline.md", "storm-graph.png"],
};

function Sheet({ id, onClose }: { id: StatusStripItemId; onClose: () => void }) {
  const list = rows[id] ?? [];
  return (
    <StatusPanel title={id} meta={id === "work" ? "2 running" : `${list.length}`} onClose={onClose}>
      {list.length === 0 ? (
        <p className="px-8 py-12 type-small text-faint">Nothing here yet.</p>
      ) : (
        <ul className="flex flex-col">
          {list.map((r) => (
            <li key={r} className="truncate rounded-md px-8 py-8 type-ui text-fg hover:bg-raised">
              {r}
            </li>
          ))}
        </ul>
      )}
    </StatusPanel>
  );
}

/** The context, at the right end of the lip: the count, then the ring in a 24px box like the pills. A phone shows the ring alone. */
const ring = (
  <span className="flex h-24 shrink-0 items-center gap-6 pl-6">
    <span className="type-mono-xs text-fg whitespace-nowrap">21k / 200k</span>
    <span className="flex size-24 items-center justify-center">
      <ContextRing used={21000} window={200000} detail="deepseek-v4.1-flash · checkpoints automatically" />
    </span>
  </span>
);

/** The model picker, under the composer at the right, beside the keys hint. */
const model = <span className="truncate px-6 type-mono-xs text-muted">openrouter/deepseek/deepseek-v4.1-flash ⌄</span>;

function Stage({ children }: { children: ReactNode }) {
  return (
    <div className="flex h-640 flex-col justify-end bg-panel p-24">
      <div className="mx-auto w-full max-w-[920px]">{children}</div>
    </div>
  );
}

function Demo({
  initial = null,
  aside: withAside,
  busy,
}: {
  initial?: StatusStripItemId | null;
  aside?: boolean;
  busy?: boolean;
}) {
  const [open, setOpen] = useState<StatusStripItemId | null>(initial);
  const [value, setValue] = useState("");
  const [asideOpen, setAsideOpen] = useState(!!withAside);
  const aside: ComposerDeckAside | null = asideOpen
    ? {
        label: "/btw",
        onClose: () => setAsideOpen(false),
        content: (
          <div className="flex flex-col gap-12 px-16 py-14">
            <p className="self-end rounded-lg bg-raised px-12 py-8 type-ui text-fg">Which of these runbooks is the oldest?</p>
            <p className="type-body text-fg">
              ops/escalation-policy — last edited 14 months ago. The on-call rotation note replaced most of it in March, so it's the likeliest to be stale.
            </p>
          </div>
        ),
      }
    : null;
  return (
    <Stage>
      <ComposerDeck
        items={items}
        open={open}
        onOpenChange={setOpen}
        trailing={ring}
        aside={aside}
        sheet={(item, close) => <Sheet id={item.id} onClose={close} />}
      >
        <Composer
          agentName="talos"
          value={value}
          onValueChange={setValue}
          onSend={() => setValue("")}
          onAttach={() => {}}
          lifted
          busy={busy}
          onStop={() => {}}
          hint={busy ? "Enter to add to this reply · Ctrl+Enter to send once it's done" : "Enter to send · Shift+Enter for a new line"}
          footTrailing={model}
        />
      </ComposerDeck>
    </Stage>
  );
}

const meta = {
  title: "Components/Chat/ComposerDeck",
  component: ComposerDeck,
  tags: ["approved"],
  parameters: { vizier: { id: "D62", replaces: "StatusStrip under the composer" } },
} satisfies Meta<typeof ComposerDeck>;

export default meta;
type Story = StoryObj<typeof meta>;

const args = { items, open: null, onOpenChange: () => {}, children: null };

/** Closed: only the back panel's lip shows above the composer, carrying the strip. */
export const Closed: Story = { args, render: () => <Demo /> };

/** An item open: the back panel grows upward into its sheet and the strip becomes the header. */
export const Open: Story = { args, render: () => <Demo initial="work" /> };

/** The agent working: the busy keys hint on the left of the line under the composer, the model picker on its right. */
export const Busy: Story = { args, render: () => <Demo busy /> };


/** `/btw`: the aside takes the pressed slot and the sheet. Pressing a strip item closes it. */
export const SideChat: Story = { args, render: () => <Demo aside /> };

/**
 * Live voice: with nothing typed, Send shows the voice icon. A call is a row in the
 * composer above the text, drawn like the recorder, and never opens the deck; the lip keeps only
 * the strip. End puts the row in its ended form.
 */
function LiveVoiceDemo({ initial }: { initial: CallState | null }) {
  const [call, setCall] = useState<CallState | null>(initial);
  const [value, setValue] = useState("");
  const [levels, setLevels] = useState<number[]>([]);
  const [seconds, setSeconds] = useState(42);
  const running = call !== null && call !== "ended" && call !== "failed";
  useEffect(() => {
    if (!running) return;
    let t = 0;
    const id = setInterval(() => {
      t += 1;
      setLevels((all) => [...all.slice(-399), t % 50 > 40 ? 0.02 : 0.2 + 0.7 * Math.random() * Math.abs(Math.sin(t / 3))]);
      setSeconds((s) => s + 0.06);
    }, 60);
    return () => clearInterval(id);
  }, [running]);
  return (
    <Stage>
      <ComposerDeck
        items={items}
        open={null}
        onOpenChange={() => {}}
        trailing={ring}
      >
        <Composer
          agentName="talos"
          value={value}
          onValueChange={setValue}
          onSend={() => setValue("")}
          onTalk={running ? undefined : () => (setSeconds(0), setLevels([]), setCall("listening"))}
          onAttach={() => {}}
          lifted
          footTrailing={model}
          call={
            call && (
              <CallRow
                state={call}
                levels={levels}
                elapsedSeconds={seconds}
                reason={call === "ended" ? "you ended the call" : undefined}
                onEnd={() => setCall("ended")}
                onRestart={() => (setSeconds(0), setLevels([]), setCall("listening"))}
                onDismiss={() => setCall(null)}
              />
            )
          }
        />
      </ComposerDeck>
    </Stage>
  );
}

/** No call yet: Send shows the voice icon until something is typed. */
export const LiveVoiceIdle: Story = { args, render: () => <LiveVoiceDemo initial={null} /> };

/** A call listening: a row in the composer, above the text. */
export const LiveVoiceCall: Story = { args, render: () => <LiveVoiceDemo initial="listening" /> };

/** The agent is answering: the reply is spoken, the deck stays closed. */
export const LiveVoiceSpeaking: Story = { args, render: () => <LiveVoiceDemo initial="speaking" /> };

/** After a failure: the reason, Start again and a close. */
export const LiveVoiceFailed: Story = {
  args,
  render: () => (
    <Stage>
      <ComposerDeck
        items={items}
        open={null}
        onOpenChange={() => {}}
        trailing={ring}
      >
        <Composer
          agentName="talos"
          value=""
          onValueChange={() => {}}
          onSend={() => {}}
          onTalk={() => {}}
          onAttach={() => {}}
          lifted
          footTrailing={model}
          call={<CallRow state="failed" reason="microphone blocked" onRestart={() => {}} onDismiss={() => {}} />}
        />
      </ComposerDeck>
    </Stage>
  ),
};
