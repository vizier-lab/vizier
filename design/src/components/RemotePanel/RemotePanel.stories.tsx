import type { Meta, StoryObj } from "@storybook/react-vite";
import { TextLink } from "../TextLink/TextLink";
import { RemotePanel } from "./RemotePanel";

const noop = () => {};

const meta = {
  title: "Components/Chat/RemotePanel",
  component: RemotePanel,
  parameters: { vizier: { id: "D74" } },
  tags: ["approved"],
  args: {
    on: false,
    tools: [
      { label: "Web browser", remote: true },
      { label: "Companion", remote: false },
    ],
    onTurnOn: noop,
    onTurnOff: noop,
    onReplace: noop,
    onClose: noop,
  },
} satisfies Meta<typeof RemotePanel>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Off: Story = {};
export const TurningOn: Story = { args: { busy: true } };
export const On: Story = { args: { on: true } };

/** Another computer has this chat: asked before it is replaced. */
export const Taken: Story = { args: { takenBy: "Mac mini" } };

/** This computer's own workspace, closed to other devices. Turning on stays possible. */
export const WebAccessOff: Story = {
  args: {
    notes: [
      <>
        Your other devices can’t reach this computer: web access is off. <TextLink href="#web-access">Open web access</TextLink>
      </>,
    ],
  },
};

/** The system refused to stay awake. */
export const MaySleep: Story = { args: { on: true, maySleep: true } };

export const Failed: Story = { args: { notes: ["Remote mode didn’t turn on: the server didn’t answer."] } };
