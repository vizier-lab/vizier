import type { Meta, StoryObj } from "@storybook/react-vite";
import { HomeRow, HomeSection } from "./HomeRow";

const meta = {
  title: "Components/Agents & dreams/HomeRow",
  component: HomeRow,
  parameters: {
    vizier: { id: "X103", replaces: null },
    docs: { description: { component: "Home's one-line rows: what is waiting for the person, and their recent conversations with any agent." } },
  },
  args: { agentId: "archivist", agentName: "Archivist", title: "Trip to Kyoto", meta: "2h", href: "#" },
  decorators: [(Story) => <div className="w-640">{Story()}</div>],
} satisfies Meta<typeof HomeRow>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Recent: Story = {
  render: () => (
    <HomeSection title="Recent" footer={<a href="#" className="mt-10 type-small text-faint hover:text-fg">All 8 agents</a>}>
      <HomeRow agentId="archivist" agentName="Archivist" title="Trip to Kyoto" working href="#" />
      <HomeRow agentId="herald" agentName="Herald" title="Draft the launch note" meta="14 min" unread href="#" />
      <HomeRow agentId="scout" agentName="Scout" title="Compare the three laptops" meta="Yesterday" href="#" />
    </HomeSection>
  ),
};

export const Waiting: Story = {
  render: () => (
    <HomeSection title="Waiting for you" footer={<button type="button" className="py-8 text-left type-small text-faint hover:text-fg">2 more</button>}>
      <HomeRow agentId="talos" agentName="Talos" title="Which folder should I use?" meta="2 questions" href="#" />
      <HomeRow agentId="ledger" agentName="Ledger" title="GitHub token" meta="to read the repository" href="#" />
      <HomeRow agentId="scout" agentName="Scout" title="Scout stopped" meta="the model refused the key" failed href="#" />
    </HomeSection>
  ),
};

export const Single: Story = {};
