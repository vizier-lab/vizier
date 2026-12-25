import type { Meta, StoryObj } from "@storybook/react-vite";
import { TextField } from "../TextField/TextField";
import { SecretPicker } from "./SecretPicker";

const meta = {
  title: "Components/Actions & inputs/SecretPicker",
  component: SecretPicker,
  tags: ["approved"],
  parameters: { vizier: { id: "X134", replaces: null } },
  args: { names: ["DISCORD_TOKEN", "GITHUB_TOKEN", "LINEAR_TOKEN"], onPick: () => {}, onAdd: () => {} },
  render: (args) => (
    <div className="flex h-320 w-320 flex-col">
      <TextField label="Bot token" mono placeholder="value" action={<SecretPicker {...args} />} />
    </div>
  ),
} satisfies Meta<typeof SecretPicker>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** Past eight, the menu starts with a filter field. */
export const Many: Story = { args: { names: Array.from({ length: 14 }, (_, i) => `SERVICE_${String.fromCharCode(65 + i)}_TOKEN`) } };

export const None: Story = { args: { names: [] } };

/** For someone who can use them but not add one. */
export const WithoutAdding: Story = { args: { onAdd: undefined } };
