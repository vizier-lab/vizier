import type { Meta, StoryObj } from "@storybook/react-vite";
import { useEffect, useState } from "react";
import { expect } from "storybook/test";
import { SigilProfilesProvider } from "../../lib/SigilProfiles";
import { CallRow, type CallState } from "./CallRow";
import { sampleLevels } from "../AudioPlayer/Waveform";

const meta = {
  title: "Components/Chat/CallRow",
  component: CallRow,
  tags: ["approved"],
  parameters: { vizier: { id: "D66", replaces: "CallPill in the composer deck's lip" } },
  args: { state: "listening", elapsedSeconds: 42, levels: sampleLevels(60, 5), onEnd: () => {} },
  argTypes: {
    state: {
      control: "select",
      options: ["connecting", "listening", "speaking", "interrupted", "reconnecting", "ended", "failed"],
    },
  },
  // Drawn where it lives: inside the composer box, above the text.
  decorators: [(Story) => <div className="w-560 max-w-full rounded-xl border border-border-strong bg-surface px-14 py-14">{Story()}</div>],
} satisfies Meta<typeof CallRow>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Listening: the waveform is the microphone, newest at the right. */
export const Listening: Story = {};

/** Nothing said yet: a faint line, waiting. */
export const Quiet: Story = { args: { levels: [], elapsedSeconds: 1 } };

/** Every state. The agent's voice is live-colored; a word shows only where there is no sound to draw. The agent working is not a call state: the activity trail shows it. */
export const States: Story = {
  render: () => {
    const live: CallState[] = ["connecting", "listening", "speaking", "interrupted", "reconnecting"];
    return (
      <div className="flex flex-col gap-14">
        {live.map((state) => (
          <CallRow key={state} state={state} elapsedSeconds={68} levels={sampleLevels(80, 3)} onEnd={() => {}} />
        ))}
        <CallRow state="ended" reason="you ended the call" onRestart={() => {}} onDismiss={() => {}} />
        <CallRow state="failed" reason="microphone blocked" onRestart={() => {}} onDismiss={() => {}} />
      </div>
    );
  },
};

/** A call as it sounds: a level every 60ms, scrolling left, flat in the pauses. */
export const Moving: Story = {
  render: () => {
    const [levels, setLevels] = useState<number[]>([]);
    const [seconds, setSeconds] = useState(0);
    useEffect(() => {
      let t = 0;
      const id = setInterval(() => {
        t += 1;
        setLevels((all) => [...all.slice(-399), t % 50 > 40 ? 0.02 : 0.2 + 0.7 * Math.random() * Math.abs(Math.sin(t / 3))]);
        setSeconds((s) => s + 0.06);
      }, 60);
      return () => clearInterval(id);
    }, []);
    return <CallRow state="speaking" levels={levels} elapsedSeconds={seconds} onEnd={() => {}} />;
  },
};

/** The two switches, working. */
export const Controls: Story = {
  render: (args) => {
    const [muted, setMuted] = useState(false);
    const [spoken, setSpoken] = useState(true);
    return <CallRow {...args} muted={muted} onMutedChange={setMuted} spokenReplies={spoken} onSpokenRepliesChange={setSpoken} />;
  },
};

const noop = () => {};
const switches = { levels: sampleLevels(80, 3), elapsedSeconds: 762, onMutedChange: noop, onSpokenRepliesChange: noop, onEnd: noop };

/** What the switches change: muted, replies as text, muted while the agent speaks, both, and an agent with no voice. */
export const Switched: Story = {
  render: () => (
    <div className="flex flex-col gap-14">
      <CallRow state="listening" {...switches} />
      <CallRow state="listening" muted {...switches} />
      <CallRow state="listening" spokenReplies={false} {...switches} />
      <CallRow state="speaking" muted {...switches} />
      <CallRow state="listening" muted spokenReplies={false} {...switches} />
      <CallRow state="listening" {...switches} onSpokenRepliesChange={undefined} />
    </div>
  ),
};

/** A phone's width: one line, and the waveform gives up the space. */
export const Narrow: Story = {
  decorators: [(Story) => <div className="w-[343px]">{Story()}</div>],
  render: () => (
    <div className="flex flex-col gap-14">
      <CallRow state="reconnecting" {...switches} />
      <CallRow state="listening" muted {...switches} />
    </div>
  ),
};

/** The voice isn't on this computer: the call goes on, and the note says how to hear it. */
export const Note: Story = {
  args: {
    onMutedChange: () => {},
    note: (
      <>
        Replies come as text.{" "}
        <button type="button" className="text-fg underline underline-offset-2">
          Download Ada’s voice
        </button>{" "}
        to hear them.
      </>
    ),
  },
};

/** The agent's voice, in its color. */
export const SpeakingInAgentColor: Story = {
  args: { state: "speaking", agentId: "ledger" },
  decorators: [(Story) => <SigilProfilesProvider profiles={{ ledger: { color: "blue" } }}>{Story()}</SigilProfilesProvider>],
  play: async ({ canvasElement }) => {
    const marks = [...canvasElement.querySelectorAll<HTMLElement>(".dot-cells.text-live")];
    expect(marks.length).toBeGreaterThan(0);
    for (const mark of marks) expect(mark.style.color).not.toBe("");
  },
};
