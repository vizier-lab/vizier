import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, within } from "storybook/test";
import { LeftOutNote } from "./LeftOutNote";

const meta = {
  title: "Components/Agents/LeftOutNote",
  component: LeftOutNote,
  parameters: {
    vizier: { id: "X123", replaces: null },
    docs: { description: { component: "What an import leaves out because the person's role can't give it. Those items stay off the page." } },
  },
  args: {
    agentName: "Pele",
    items: [
      { name: "Run commands", reason: "needs permission to run commands" },
      { name: "weather", reason: "a function: needs permission to add functions" },
      { name: "Deploy failed", reason: "a public webhook: needs permission to open webhooks" },
    ],
  },
} satisfies Meta<typeof LeftOutNote>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Several: Story = {
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByText("weather")).toBeInTheDocument();
  },
};

/** Nothing left out: nothing is drawn. */
export const Nothing: Story = { args: { items: [] } };
