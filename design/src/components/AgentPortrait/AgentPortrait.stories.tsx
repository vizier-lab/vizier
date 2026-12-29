import type { Meta, StoryObj } from "@storybook/react-vite";
import { AgentHeader } from "../AgentHeader/AgentHeader";
import { SigilProfilesProvider } from "../../lib/SigilProfiles";
import { AGENT_CAPABILITIES, AgentPortrait, type AgentCapability } from "./AgentPortrait";
import { AgentPortraits } from "./AgentPortraits";

const PICTURE =
  "data:image/svg+xml;utf8," +
  encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" fill="midnightblue"/><circle cx="43" cy="20" r="9" fill="moccasin"/><path d="M0 42 16 27l13 12 10-8 25 19v14H0z" fill="slategray"/><path d="M0 52q17-12 33-4t31-3v19H0z" fill="black"/></svg>');

const BASE: AgentCapability[] = ["memory", "skills", "schedule"];
const MANY: AgentCapability[] = [...AGENT_CAPABILITIES];

const meta = {
  title: "Components/Agents & dreams/AgentPortrait",
  component: AgentPortrait,
  parameters: { vizier: { id: "X141", replaces: null } },
  args: {
    agentId: "archivist",
    name: "Archivist",
    description: "Keeps long-term notes and answers questions about past work.",
    model: "anthropic/claude-opus-5-6",
    owner: "ganes",
    capabilities: MANY,
    managesAgents: true,
  },
  decorators: [
    (Story) => (
      <SigilProfilesProvider profiles={{ herald: { color: "magenta" }, scout: { color: "purple" }, scribe: { style: "bauhaus", color: "cyan" } }}>
        <Story />
      </SigilProfilesProvider>
    ),
  ],
} satisfies Meta<typeof AgentPortrait>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

export const WithPicture: Story = {
  args: { agentId: "herald", name: "Herald", imageSrc: PICTURE, owner: "rani", capabilities: [...BASE, "web", "voice", "dreams"], managesAgents: false },
};

/** Every kind of face, someone else's agent, one with nothing said about it, and words too long for the card. */
export const Faces: Story = {
  render: (args) => (
    <div className="flex flex-wrap items-start gap-16">
      <AgentPortrait {...args} />
      <AgentPortrait agentId="scout" name="Scout" description="Looks things up on the web." model="openai/gpt-5-mini" owner="rani" capabilities={[...BASE, "web", "reads"]} />
      <AgentPortrait agentId="scribe" name="Scribe" description="Takes meeting notes." model="ollama/llama3.3:70b" capabilities={[...BASE, "voice", "learns"]} />
      <AgentPortrait agentId="porter" name="Porter" />
      <AgentPortrait agentId="treasurer" name="Treasurer" owner="rani" capabilities={[...BASE, "learns", "dreams"]} />
      <AgentPortrait
        agentId="long"
        name="The keeper of every record this household has ever made"
        description={"Reads, sorts and files everything that arrives, then says what matters. ".repeat(4)}
        model="openrouter/some-vendor/a-very-long-model-name-instruct-2026-12"
        owner="a-very-long-username-for-the-person-who-keeps-it"
        capabilities={MANY}
      />
    </div>
  ),
};

/** Over the face and name in a chat: rest on it. */
export const OverAFace: Story = {
  args: { agentId: "herald", name: "Herald", imageSrc: PICTURE },
  render: (args) => (
    <AgentPortraits cardFor={() => <AgentPortrait {...args} />}>
      <div className="relative min-h-480">
        <p className="absolute top-32 left-0 w-480 type-prose text-fg">{"What is behind the card shows through it, blurred. ".repeat(9)}</p>
        <AgentHeader agentId={args.agentId} name={args.name} image={args.imageSrc} time="14:02" />
      </div>
    </AgentPortraits>
  ),
};
