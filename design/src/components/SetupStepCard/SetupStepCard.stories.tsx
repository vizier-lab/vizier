import type { Meta, StoryObj } from "@storybook/react-vite";
import { Button } from "../Button/Button";
import { Callout } from "../Callout/Callout";
import { TextLink } from "../TextLink/TextLink";
import { SetupStepCard } from "./SetupStepCard";

const meta = {
  title: "Components/Agents & dreams/SetupStepCard",
  component: SetupStepCard,
  tags: ["approved"],
  parameters: { vizier: { id: "X54", replaces: "webui/app/components/SetupProgress.tsx" } },
  args: { step: 2, state: "current", title: "Create your first agent", description: "Pick a model, give it a name, and choose what it may do. You can change everything later." },
  decorators: [(Story) => <ol className="flex w-760 flex-col gap-16">{Story()}</ol>],
} satisfies Meta<typeof SetupStepCard>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Home, first run. */
export const FirstRun: Story = {
  render: () => (
    <>
      <SetupStepCard step={1} state="done" title="Add a provider" description="Anthropic connected · key saved." action={<TextLink size="ui" href="#">Manage</TextLink>} />
      <SetupStepCard step={2} state="current" title="Create your first agent" description="Pick a model, give it a name, and choose what it may do. You can change everything later." action={<Button variant="primary" icon="plus">Create agent</Button>} />
      <SetupStepCard step={3} state="upcoming" title="Talk to it anywhere" description="Chat here, or connect Discord and Telegram from the agent's Channels page." />
      <li className="list-none">
        <Callout>No API key? Ollama runs open models on this machine, no key needed.</Callout>
      </li>
    </>
  ),
};

/** The current step worked through in place: the provider list sits inside it. */
export const WithContent: Story = {
  render: () => (
    <>
      <SetupStepCard step={1} state="current" title="Connect a model provider" description="Agents need a model to think with.">
        <div className="rounded-lg border border-border bg-ground px-14 py-12 type-small text-muted">The provider list and its key form go here.</div>
      </SetupStepCard>
      <SetupStepCard step={2} state="upcoming" title="Create your first agent" description="Three short steps, or every setting." />
    </>
  ),
};

/** Someone who may create agents while no provider is connected and they can't connect one. */
export const AskAnAdmin: Story = {
  render: () => (
    <li className="list-none">
      <Callout>You can create agents here, but no model provider is connected yet. Ask an admin of this Vizier to connect one.</Callout>
    </li>
  ),
};
