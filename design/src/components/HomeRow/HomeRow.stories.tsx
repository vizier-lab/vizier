import type { Meta, StoryObj } from "@storybook/react-vite";
import { HomeRow } from "./HomeRow";

const meta = {
  title: "Components/Agents & dreams/HomeRow",
  component: HomeRow,
  parameters: {
    vizier: { id: "X103", replaces: null },
    docs: { description: { component: "Home's rows for what waits for the person: a question, a secret or a failed agent." } },
  },
  args: { agentId: "archivist", name: "Archivist", title: "Which folder should I use?", action: "Answer", href: "#" },
  decorators: [(Story) => <ul className="flex w-640 flex-col items-center">{Story()}</ul>],
} satisfies Meta<typeof HomeRow>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Waiting: Story = {
  render: () => (
    <>
      <HomeRow agentId="talos" name="Talos" title="Which folder should I use?" action="Answer" href="#" />
      <HomeRow agentId="ledger" name="Ledger" title="GitHub token" action="Enter" href="#" />
      <HomeRow agentId="scout" name="Scout" title="The model refused the key" action="Fix" href="#" />
    </>
  ),
};

export const Single: Story = {};
