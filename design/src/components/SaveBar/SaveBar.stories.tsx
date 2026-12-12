import type { Meta, StoryObj } from "@storybook/react-vite";
import { SaveBar } from "./SaveBar";

const meta = {
  title: "Components/Layout/SaveBar",
  component: SaveBar,
  parameters: {
    vizier: { id: "X101", replaces: null },
    docs: {
      description: {
        component:
          "The foot of a settings page while something is unsaved: what saving will do, Discard and Save. It appears only when there is a change and says whether the agent restarts, in place of a second question.",
      },
    },
  },
  args: { message: "Saving restarts Talos. What it is doing now stops.", onSave: () => {}, onDiscard: () => {} },
} satisfies Meta<typeof SaveBar>;

export default meta;
type Story = StoryObj<typeof meta>;

/** A change that needs the agent rebuilt. */
export const Restarts: Story = {};

/** Only the face or self-management changed. */
export const NoRestart: Story = { args: { message: "Saving doesn’t restart Talos." } };

export const Saving: Story = { args: { saving: true } };

/** The server refused the change; the page keeps it. */
export const Refused: Story = { args: { error: "The model claude-x isn’t offered by Anthropic." } };
