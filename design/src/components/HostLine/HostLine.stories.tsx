import type { Meta, StoryObj } from "@storybook/react-vite";
import { Composer } from "../Composer/Composer";
import { HostLine } from "./HostLine";

const noop = () => {};

const meta = {
  title: "Components/Chat/HostLine",
  component: HostLine,
  parameters: { vizier: { id: "D75" } },
  tags: ["approved"],
  args: { children: "Using MacBook Pro’s web browser" },
  // It sits just over the message box, in line with its text.
  render: (args) => (
    <div className="w-720 max-w-full">
      <HostLine {...args} className="px-10 pb-8" />
      <Composer agentName="Archivist" value="" onValueChange={noop} onSend={noop} onAttach={noop} />
    </div>
  ),
} satisfies Meta<typeof HostLine>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Connected: Story = {};

const OFFLINE = "MacBook Pro is offline. Its web browser can’t be used.";
export const Offline: Story = { args: { offline: true, children: OFFLINE } };

const onPhone: Story["render"] = (args) => (
  <div className="w-340 max-w-full">
    <HostLine {...args} className="px-10 pb-8" />
    <Composer phone agentName="Archivist" value="" onValueChange={noop} onSend={noop} onAttach={noop} />
  </div>
);
export const Phone: Story = { render: onPhone };
export const PhoneOffline: Story = { args: Offline.args, render: onPhone };
