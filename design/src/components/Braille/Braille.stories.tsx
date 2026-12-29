import type { Meta, StoryObj } from "@storybook/react-vite";
import { Braille } from "./Braille";

const meta = {
  title: "Components/Feedback/Braille",
  component: Braille,
  tags: ["approved"],
  parameters: {
    vizier: { id: "X146", replaces: null },
    docs: { description: { component: "The spinner beside words that say what is happening: a loading button, a line of work in the chat. It takes the color and size of its text." } },
  },
} satisfies Meta<typeof Braille>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {
  render: () => (
    <div className="flex flex-col gap-12 text-fg">
      <span className="flex items-center gap-6 type-ui">
        <Braille /> Saving…
      </span>
      <span className="flex items-center gap-8 type-heading">
        <Braille /> Signing in…
      </span>
    </div>
  ),
};
