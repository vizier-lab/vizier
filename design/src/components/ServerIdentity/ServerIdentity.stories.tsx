import type { Meta, StoryObj } from "@storybook/react-vite";
import { Button } from "../Button/Button";
import { ServerIdentity } from "./ServerIdentity";

const meta = {
  title: "Components/Data display/ServerIdentity",
  component: ServerIdentity,
  parameters: {
    vizier: { id: "X126", replaces: null },
    docs: { description: { component: "The server a sign-in or trust step is about, in the desktop app: its initial, address and the version it runs." } },
  },
  args: { host: "team.example.com", detail: "Vizier 0.35 · API 1.0" },
  decorators: [(Story) => <div className="max-w-sm">{Story()}</div>],
} satisfies Meta<typeof ServerIdentity>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

export const WithChange: Story = {
  args: { action: <Button size="sm" variant="secondary">Change</Button> },
};

export const LongAddress: Story = {
  args: { host: "vizier.internal.research-lab.example.org:8443", action: <Button size="sm" variant="secondary">Change</Button> },
};
