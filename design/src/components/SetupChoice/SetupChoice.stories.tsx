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
