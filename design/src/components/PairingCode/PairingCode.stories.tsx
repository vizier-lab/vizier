import type { Meta, StoryObj } from "@storybook/react-vite";
import { PairingCode } from "./PairingCode";

const meta = {
  title: "Components/Integrations & settings/PairingCode",
  component: PairingCode,
  tags: ["review"],
  parameters: { vizier: { id: "X96", replaces: null } },
  args: {
    code: "ABCD-EFGH",
    instruction: "Enter this code on the phone with this number",
    steps: "WhatsApp › Linked devices › Link a device › Link with phone number instead",
    expiry: "Expires in 2:41",
  },
  decorators: [(Story) => <div className="w-630">{Story()}</div>],
} satisfies Meta<typeof PairingCode>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Code: Story = {};

export const Waiting: Story = { args: { code: undefined, expiry: undefined } };
