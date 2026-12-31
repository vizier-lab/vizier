import type { Meta, StoryObj } from "@storybook/react-vite";
import { useEffect, useState } from "react";
import { AudioPlayer } from "./AudioPlayer";
import { sampleLevels } from "./Waveform";

const meta = {
  title: "Components/Chat/AudioPlayer",
  component: AudioPlayer,
  tags: ["approved"],
  parameters: { vizier: { id: "X45", replaces: "webui/app/components/VoiceMessagePlayer.tsx" } },
  args: {
    playing: false,
    onPlayingChange: () => {},
    position: 15,
    duration: 42,
    levels: sampleLevels(48),
    transcript: "All three handled the 2.1M-passage corpus. sqlite-vec keeps p99 under forty milliseconds on one node, which is why I would start there.",
  },
  decorators: [(Story) => <div className="w-396">{Story()}</div>],
} satisfies Meta<typeof AudioPlayer>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Paused: Story = {
  render: function Render(args) {
    const [playing, setPlaying] = useState(false);
    const [speed, setSpeed] = useState(1);
    return <AudioPlayer {...args} playing={playing} onPlayingChange={setPlaying} speed={speed} onSpeedChange={setSpeed} />;
  },
};

export const Playing: Story = { args: { playing: true, position: 28 } };

/** Its sound has not been read (a long recording, or one kept elsewhere): a still row, lit as it plays. */
export const WithoutLevels: Story = { args: { levels: undefined } };

/** A live voice message just heard: the recording plays at once, the transcript is on its way. */
export const Transcribing: Story = { args: { transcribing: true, transcript: undefined, position: 0, duration: 3 } };

/** A live voice reply still being spoken: the recording is not here yet, the transcript already is. */
export const Pending: Story = { args: { pending: true, levels: undefined, transcript: "Two meetings tomorrow: stand-up at 9:30 and the vendor call at 11.", position: 0, duration: 0 } };

/** A live voice reply as it is spoken: the waveform plays along with the voice, the transcript is open to read along. */
export const Speaking: Story = {
  args: { pending: true, live: true, defaultShowTranscript: true, duration: 0 },
  render: function Render(args) {
    const [levels, setLevels] = useState<number[]>([]);
    const [seconds, setSeconds] = useState(0);
    useEffect(() => {
      let t = 0;
      const id = setInterval(() => {
        t += 1;
        setLevels((all) => [...all.slice(-399), t % 40 > 34 ? 0.03 : 0.25 + 0.6 * Math.random() * Math.abs(Math.sin(t / 2.5))]);
        setSeconds((s) => s + 0.06);
      }, 60);
      return () => clearInterval(id);
    }, []);
    return <AudioPlayer {...args} levels={levels} position={seconds} />;
  },
};
