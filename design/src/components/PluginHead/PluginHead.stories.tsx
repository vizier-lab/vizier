import type { Meta, StoryObj } from "@storybook/react-vite";
import { TextLink } from "../TextLink/TextLink";
import { PluginHead } from "./PluginHead";

const meta = {
  title: "Components/Plugins/PluginHead",
  component: PluginHead,
  tags: ["needs-review"],
  parameters: { vizier: { id: "X141" } },
  args: {
    name: "Data Guard",
    version: "1.4.0",
    summary: "Stops customer data from leaving in messages, tool calls and replies.",
    meta: ["Harbour IT", "MIT", <TextLink key="home" href="#home">Home page</TextLink>],
  },
  decorators: [(Story) => <div className="w-640 max-w-full">{Story()}</div>],
} satisfies Meta<typeof PluginHead>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** Its icon can't be loaded: the package stands in. */
export const BrokenIcon: Story = { args: { icon: "/nothing.svg" } };

/** Only what a manifest must have. */
export const Bare: Story = { args: { summary: "Looks up tickets.", meta: [] } };

export const LongText: Story = {
  args: { name: "Averyveryverylongnamewithoutanyspacesthathastobebrokensomewhere", summary: "A summary that goes on for longer than anyone would like, as authors sometimes write, and so runs over several lines on a phone." },
  globals: { viewport: { value: "mobile1" } },
};
