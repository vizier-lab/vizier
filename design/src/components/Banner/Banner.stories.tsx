import type { Meta, StoryObj } from "@storybook/react-vite";
import { Button } from "../Button/Button";
import { ProgressBar } from "../ProgressBar/ProgressBar";
import { Banner } from "./Banner";

const meta = {
  title: "Components/Feedback/Banner",
  component: Banner,
  tags: ["approved"],
  parameters: { vizier: { id: "D26", replaces: null } },
  args: { tone: "offline", title: "Connection lost · reconnecting in 3 s", actions: <Button variant="ghost" size="sm">Retry now</Button> },
  argTypes: { tone: { control: "inline-radio", options: ["offline", "reconnected", "working", "failed"] } },
  decorators: [(Story) => <div className="w-860">{Story()}</div>],
} satisfies Meta<typeof Banner>;

export default meta;
type Story = StoryObj<typeof meta>;

/**
 * Also used inline in chat.
 *
 * The offline tone says what is unavailable, so it carries a second line: the condition in the
 * title, what stops working and what keeps working in the message.
 */
export const Offline: Story = {
  args: {
    title: "Vizier can't reach the engine",
    message: "Replies and new conversations need a connection. What is already open stays readable.",
  },
  play: async ({ canvasElement }) => {
    const said = canvasElement.textContent ?? "";
    if (!said.includes("Replies and new conversations need a connection.")) {
      throw new Error("the offline banner does not say what is unavailable");
    }
  },
};

export const Reconnected: Story = { args: { tone: "reconnected", title: "Back online · 2 queued messages sent", actions: undefined } };

/** Work under way that ends on its own, such as the desktop app updating itself. */
export const Working: Story = {
  args: {
    tone: "working",
    title: "Updating Vizier to 0.18.0",
    actions: undefined,
    children: <ProgressBar compact label="Downloading Vizier 0.18.0" value={62} detail="62% · 41.2 MB of 66.5 MB" />,
  },
};

/** The same, at a stage with no measure: the bar runs without a number. */
export const WorkingUnmeasured: Story = {
  args: {
    tone: "working",
    title: "Installing Vizier 0.18.0…",
    actions: undefined,
    children: <ProgressBar compact label="Installing Vizier 0.18.0" />,
  },
};

/** The agent-failed banner, with its actions. */
export const Failed: Story = {
  args: {
    tone: "failed",
    title: 'Scribe couldn\'t start: model "llama3.3:70b" not found on Ollama.',
    message: "Failed 3 times · retrying in 40 s. Messages you send now wait in line until it starts.",
    actions: (
      <>
        <Button icon="refresh">Retry now</Button>
        <Button icon="agent">Open config</Button>
      </>
    ),
  },
};

/** A driver trying its app: it works in the person's view, and Stop ends it. */
export const TestRun: Story = {
  args: {
    tone: "working",
    title: "Archivist is testing v5",
    children: <p className="type-small text-muted">On a copy of your data. Nothing here is saved.</p>,
    actions: <Button size="sm">Stop</Button>,
  },
};
