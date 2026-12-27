import type { Meta, StoryObj } from "@storybook/react-vite";
import { ManagedField } from "./ManagedField";

const meta = {
  title: "Components/Integrations & settings/ManagedField",
  component: ManagedField,
  tags: ["needs-review"],
  parameters: { vizier: { id: "X140" } },
  args: { label: "API key" },
  decorators: [(Story) => <div className="w-460 max-w-full">{Story()}</div>],
} satisfies Meta<typeof ManagedField>;

export default meta;
type Story = StoryObj<typeof meta>;

/** A secret: only whose it is. */
export const Default: Story = {};

export const WithValue: Story = { args: { label: "Results per search", value: "10" } };

export const LongValue: Story = { args: { label: "Address", value: "https://search.example.com/a/rather/long/path/that/goes/on/and/on", helper: "The key is sent here." } };
