import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { newSeed, type AgentProfile } from "../../lib/agentFace";
import { ProfileCard } from "./ProfileCard";

const meta = {
  title: "Components/Actions & inputs/ProfileCard",
  component: ProfileCard,
  tags: ["approved"],
  parameters: {
    vizier: { id: "X97" },
    docs: {
      description: {
        component:
          "The Profile card of the New agent dialog's Identity step: style, color and pattern for an agent that does not exist yet. Where the Preview card is hidden (below the large breakpoint) the card shows the face itself.",
      },
    },
  },
  args: { agentId: "ledger", onStyle: () => {}, onColor: () => {}, onReroll: () => {}, onResetSeed: () => {} },
} satisfies Meta<typeof ProfileCard>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Playground: Story = {
  render: function Render(args) {
    const [profile, setProfile] = useState<AgentProfile>({ color: "green" });
    return (
      <div className="max-w-600">
        <ProfileCard
          {...args}
          profile={profile}
          onStyle={(style) => setProfile({ ...profile, style })}
          onColor={(color) => setProfile({ ...profile, color })}
          onReroll={() => setProfile({ ...profile, seed: newSeed(profile.seed) })}
          onResetSeed={() => setProfile({ ...profile, seed: undefined })}
        />
      </div>
    );
  },
};

export const Rerolled: Story = {
  render: (args) => (
    <div className="max-w-600">
      <ProfileCard {...args} profile={{ style: "ring", color: "purple", seed: "k3f9zq" }} />
    </div>
  ),
};
