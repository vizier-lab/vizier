import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { Composer } from "../Composer/Composer";
import { SpeechPanel, SpeechRow } from "./SpeechDownload";

const meta = {
  title: "Components/Chat/SpeechDownload",
  component: SpeechPanel,
  tags: ["approved"],
  parameters: { vizier: { id: "X137", replaces: null } },
  args: { title: "", children: null, onClose: () => {} },
  // Drawn where it lives: inside the message box, so typing goes on.
  decorators: [(Story) => <div className="flex min-h-300 w-560 max-w-full flex-col justify-end">{Story()}</div>],
} satisfies Meta<typeof SpeechPanel>;

export default meta;
type Story = StoryObj<typeof meta>;

const nothing = () => {};
const LISTENING = { use: "Listening", name: "ggml-small", size: "488 MB" };
const SPEAKING = { use: "Speaking", name: "Kokoro-82M", size: "327 MB" };

function Box({ panel, row }: { panel?: React.ReactNode; row?: React.ReactNode }) {
  const [value, setValue] = useState("");
  return (
    <Composer
      agentName="Ada"
      value={value}
      onValueChange={setValue}
      onSend={nothing}
      onAttach={nothing}
      onMic={nothing}
      onTalk={nothing}
      opened={panel ? { content: panel, onClose: nothing } : null}
      call={row}
    />
  );
}

/** Before a model's first download. */
export const Question: Story = {
  render: () => (
    <Box
      panel={
        <SpeechPanel
          title="Download Ada’s speech models?"
          models={[LISTENING, SPEAKING]}
          action={{ label: "Download 815 MB", onClick: nothing }}
          decline={{ label: "Not now", onClick: nothing }}
          onClose={nothing}
        >
          Ada listens and speaks on this computer, not on the server. You download the models once, for every agent that uses them.
        </SpeechPanel>
      }
    />
  ),
};

/** Only one of the two is missing. */
export const OneModel: Story = {
  render: () => (
    <Box
      panel={
        <SpeechPanel
          title="Download Ada’s speech model?"
          models={[LISTENING]}
          action={{ label: "Download 488 MB", onClick: nothing }}
          decline={{ label: "Not now", onClick: nothing }}
          onClose={nothing}
        >
          Ada listens on this computer, not on the server. You download the model once, for every agent that uses it.
        </SpeechPanel>
      }
    />
  ),
};

export const Downloading: Story = {
  render: () => <Box row={<SpeechRow label="Downloading" progress={{ value: 42, amount: "342 of 815 MB" }} close={{ label: "Cancel download", onClick: nothing }} />} />,
};

/** The microphone never turns on by itself. */
export const Ready: Story = {
  render: () => <Box row={<SpeechRow label="Ready to talk" action={{ label: "Start call", onClick: nothing }} close={{ label: "Dismiss", onClick: nothing }} />} />,
};

export const Failed: Story = {
  render: () => (
    <Box
      row={
        <SpeechRow
          failed
          label="Download failed"
          note="There’s no internet connection."
          action={{ label: "Try again", onClick: nothing }}
          close={{ label: "Dismiss", onClick: nothing }}
        />
      }
    />
  ),
};

export const NoSpace: Story = {
  render: () => (
    <Box
      panel={
        <SpeechPanel title="Not enough disk space" action={{ label: "Try again", onClick: nothing }} onClose={nothing}>
          Ada’s speech models need 815 MB, and only 310 MB is free. Free up at least 505 MB, then try again.
        </SpeechPanel>
      }
    />
  ),
};

/** In a browser, which can't hold the models. */
export const Browser: Story = {
  render: () => (
    <Box
      panel={
        <SpeechPanel title="Talking to Ada needs the desktop app" onClose={nothing}>
          Ada listens and speaks on your computer, and a browser can’t do that. Open this chat in the Vizier app. To talk here too, Ada’s owner can choose a hosted speech provider.
        </SpeechPanel>
      }
    />
  ),
};
