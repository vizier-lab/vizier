import type { Meta, StoryObj } from "@storybook/react-vite";
import { HomeRow } from "./HomeRow";

const meta = {
  title: "Components/Agents & dreams/HomeRow",
  component: HomeRow,
  parameters: {
    vizier: { id: "X103", replaces: null },
    docs: { description: { component: "Home's rows for what waits for the person: a question, a secret or a failed agent." } },
  },
  args: { agentId: "archivist", title: "Which folder should I use?", detail: "Archivist · 2 questions", action: "Answer", href: "#" },
  decorators: [(Story) => <div className="w-640">{Story()}</div>],
} satisfies Meta<typeof HomeRow>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Waiting: Story = {
  render: () => (
    <ul>
      <HomeRow agentId="talos" title="Which folder should I use?" detail="Talos · 2 questions" action="Answer" href="#" />
      <HomeRow agentId="ledger" title="GitHub token" detail="Ledger · to read the repository" action="Enter" href="#" />
      <HomeRow agentId="scout" title="Scout stopped" detail="Scout · the model refused the key" action="Fix" href="#" />
    </ul>
  ),
};

export const Single: Story = {};
