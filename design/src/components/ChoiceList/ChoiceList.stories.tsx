import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, within } from "storybook/test";
import { ChoiceList } from "./ChoiceList";

type Who = "all" | "chosen";

const meta = {
  title: "Components/Integrations & settings/ChoiceList",
  component: ChoiceList<Who>,
  tags: ["needs-review"],
  parameters: { vizier: { id: "X139" } },
  args: {
    label: "Which agents",
    value: "all",
    options: [
      { value: "all", label: "All agents", hint: "The 14 there are now, and every new one" },
      { value: "chosen", label: "Chosen agents", hint: "The rest can still add it themselves" },
    ],
    onChange: fn(),
  },
  decorators: [(Story) => <div className="w-460 max-w-full">{Story()}</div>],
} satisfies Meta<typeof ChoiceList<Who>>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {
  play: async ({ args, canvasElement }) => {
    await userEvent.click(within(canvasElement).getByRole("radio", { name: "Chosen agents" }));
    await expect(args.onChange).toHaveBeenCalledWith("chosen");
  },
};

export const Disabled: Story = { args: { disabled: true } };
