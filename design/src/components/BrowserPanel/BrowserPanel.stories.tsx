import type { Meta, StoryObj } from "@storybook/react-vite";
import { BrowserPanel } from "./BrowserPanel";

const noop = () => {};

const meta = {
  title: "Components/Chat/BrowserPanel",
  component: BrowserPanel,
  tags: ["approved"],
  parameters: { vizier: { id: "D72" } },
  args: { host: "fares.example", path: "/login", onHandBack: noop, onHide: noop },
} satisfies Meta<typeof BrowserPanel>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Before the browser window is laid over the box; after that, the page fills it. */
export const Driving: Story = {};
