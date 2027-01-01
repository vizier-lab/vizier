import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { EmptyState } from "../EmptyState/EmptyState";
import { BrowserWindow } from "./BrowserWindow";

// Someone else's site, so it is light in both themes.
const PAGE = `<svg xmlns="http://www.w3.org/2000/svg" width="900" height="460" font-family="sans-serif">
<rect width="900" height="460" fill="white"/><text x="32" y="46" font-size="22" font-weight="800" fill="royalblue">shop</text>
<rect y="70" width="900" height="1" fill="gainsboro"/><text x="32" y="130" font-size="30" fill="darkslategray">Checkout</text>
<g fill="none" stroke="silver"><rect x="32" y="160" width="390" height="56" rx="8"/><rect x="32" y="232" width="390" height="56" rx="8"/></g>
<g fill="darkslategray" font-size="18"><text x="48" y="194">Street</text><text x="48" y="266">City</text></g>
<rect x="32" y="310" width="150" height="52" rx="8" fill="royalblue"/><text x="76" y="342" font-size="18" fill="white">Continue</text></svg>`;

const frame = { src: `data:image/svg+xml,${encodeURIComponent(PAGE)}`, width: 900, height: 460 };
const noop = () => {};

const meta = {
  title: "Components/Projects/BrowserWindow",
  component: BrowserWindow,
  parameters: { vizier: { id: "D94", replaces: null } },
  args: {
    agent: "Oz",
    tabs: [
      { id: "t1", label: "Shop", title: "http://localhost:3000/" },
      { id: "t2", label: "Checkout", title: "http://localhost:3000/checkout" },
      { id: "t3", label: "Introduction to Vizier and its two editions", title: "https://www.vizier.rs/docs/" },
    ],
    value: "t2",
    address: "http://localhost:3000/checkout",
    frame,
    muted: false,
    onTab: noop, onCloseTab: noop, onNewTab: noop, onAddress: noop, onGo: noop, onNavigate: noop, onToggleSound: noop, onPageInput: noop,
  },
  decorators: [(Story) => <div className="flex h-560 w-full max-w-960 flex-col bg-panel pt-12 *:flex-1">{Story()}</div>],
} satisfies Meta<typeof BrowserWindow>;

export default meta;
type Story = StoryObj<typeof meta>;

/** The page is the person's from the start. */
export const Yours: Story = {
  render: (args) => {
    const [value, setValue] = useState(args.value);
    const [address, setAddress] = useState(args.address);
    return <BrowserWindow {...args} value={value} onTab={setValue} address={address} onAddress={setAddress} />;
  },
};

/** The agent has the tab while it is at work in it. A click on the page, or Stop, ends that. */
export const AgentHere: Story = { args: { agentTab: "t2", doing: "Typing “12 Harbour Street”", target: { x: 32, y: 160, w: 390, h: 56 }, onStop: noop } };

/** The agent is in another tab, which its pointer marks. This one stays the person's. */
export const AgentElsewhere: Story = { args: { agentTab: "t1", onStop: noop } };

/** Something only the person can do. They already have the page. */
export const NeedsYou: Story = {
  args: { ask: { title: "Sign in to localhost:3000", detail: "The orders are behind the login.", onDone: noop, onSkip: noop } },
};

/** The message box floats over the foot of the page; at the page's end, scrolling on brings it out. */
export const UnderTheMessageBox: Story = {
  args: { under: "88px", atEnd: true, ask: { title: "Sign in to localhost:3000", onDone: noop, onSkip: noop } },
  decorators: [
    (Story) => (
      <div className="relative flex flex-col *:first:flex-1">
        {Story()}
        <div className="absolute inset-x-24 bottom-16 h-56 rounded-xl surface-lifted p-16 type-ui text-muted shadow-lift">Message Oz</div>
      </div>
    ),
  ],
};

export const NewTab: Story = {
  args: {
    tabs: [{ id: "t1", label: "New tab" }],
    value: "t1",
    address: "",
    onNavigate: undefined,
    children: <EmptyState icon="globe" className="m-auto" title="New tab" message="Enter an address above." />,
  },
};

/** Before the first picture arrives. */
export const Loading: Story = { args: { frame: undefined } };
