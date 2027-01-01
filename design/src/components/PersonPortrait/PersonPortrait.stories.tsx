import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fireEvent, screen, waitFor, within } from "storybook/test";
import { defaultLook, FACE_GROUNDS, FACE_HAIRS, FACE_SKINS } from "../../lib/face";
import { AgentName } from "../AgentName/AgentName";
import { AgentPortrait } from "../AgentPortrait/AgentPortrait";
import { AgentPortraits } from "../AgentPortrait/AgentPortraits";
import { Avatar } from "../Avatar/Avatar";
import { PersonPortrait } from "./PersonPortrait";

const AGENTS = ["aria", "milo", "nori", "herald", "scout"].map((id) => ({ id, name: id }));

const meta = {
  title: "Components/People/PersonPortrait",
  component: PersonPortrait,
  parameters: { vizier: { id: "X149", replaces: null } },
  args: {
    userId: "rina",
    name: "Rina Hartono",
    username: "rina",
    role: "Member",
    bio: "Plans what ships and when. Best reached before lunch.",
    look: { ...defaultLook("rina"), hair: "variant12", hair_color: FACE_HAIRS.Brown, skin: FACE_SKINS.Sand, ground: FACE_GROUNDS.Rose },
    agents: AGENTS.slice(0, 2),
  },
} satisfies Meta<typeof PersonPortrait>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** Someone who changed nothing, one agent in common, 1,000 of them, none, and words too long for the card. */
export const Kinds: Story = {
  render: (args) => (
    <div className="flex flex-wrap items-start gap-16">
      <PersonPortrait userId="bayu" name="bayu" username="bayu" role="Member" agents={AGENTS.slice(0, 1)} />
      <PersonPortrait userId="sari" name="Sari" username="sari" role="Admin" bio="Runs the support desk." agents={AGENTS} agentCount={1000} />
      <PersonPortrait {...args} agents={[]} />
      <PersonPortrait
        userId="long"
        name="The person who keeps every record this household has ever made"
        username="a-very-long-username-for-the-person-who-keeps-it"
        role="Keeper of records and other things"
        bio={"Reads, sorts and files everything that arrives, then says what matters. ".repeat(4)}
        agents={AGENTS}
      />
    </div>
  ),
};

/** One card at a time for both kinds: from a person straight to an agent. */
export const PeopleAndAgents: Story = {
  render: (args) => (
    <AgentPortraits
      cardFor={(id) => (id === "aria" ? <AgentPortrait agentId="aria" name="Aria" description="Keeps the plan." /> : null)}
      personFor={(id) => (id === "rina" ? <PersonPortrait {...args} /> : null)}
    >
      <div className="flex min-h-480 flex-col items-start gap-24">
        <button type="button" data-person="rina" data-testid="person" className="flex rounded-md">
          <Avatar userId="rina" name="Rina Hartono" look={args.look} size="md" square />
        </button>
        <AgentName agentId="aria" data-testid="agent">
          Aria
        </AgentName>
      </div>
    </AgentPortraits>
  ),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const person = canvas.getByTestId("person");
    fireEvent.pointerOver(person, { pointerType: "touch" });
    await new Promise((done) => setTimeout(done, 300));
    await expect(screen.queryByRole("tooltip")).toBeNull();
    fireEvent.pointerOver(person, { pointerType: "mouse" });
    await waitFor(() => expect(screen.getByRole("tooltip")).toHaveTextContent("@rina"));
    fireEvent.pointerOver(canvas.getByTestId("agent"), { pointerType: "mouse" });
    await waitFor(() => expect(screen.getByRole("tooltip")).toHaveTextContent("Keeps the plan."));
    await expect(screen.getAllByRole("tooltip")).toHaveLength(1);
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("tooltip")).toBeNull());
  },
};
