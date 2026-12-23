import type { Meta, StoryObj } from "@storybook/react-vite";
import { SetupChoice } from "./SetupChoice";

const meta = {
  title: "Components/Actions & inputs/SetupChoice",
  component: SetupChoice,
  parameters: {
    vizier: { id: "X102", replaces: null },
    docs: { description: { component: "Ways to set something up, each a row that goes on at once: Guided or Custom when creating an agent." } },
  },
  args: {
    label: "How do you want to set it up?",
    onChoose: () => {},
    options: [
      { key: "guided", title: "Guided", description: "Three short steps." },
      { key: "custom", title: "Custom", description: "Every setting." },
    ],
  },
} satisfies Meta<typeof SetupChoice>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** The desktop app's first run: where Vizier runs, each a place with its mark. */
export const WhereVizierRuns: Story = {
  args: {
    label: "Where should your agents run?",
    options: [
      { key: "local", icon: "monitor", title: "On this computer", description: "Vizier runs inside this app. Your agents, memory and files stay on this machine." },
      { key: "server", icon: "server", title: "On a server", description: "Sign in to a Vizier that you, your team or your household already runs." },
    ],
  },
};
