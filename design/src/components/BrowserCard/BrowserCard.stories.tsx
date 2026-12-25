import type { Meta, StoryObj } from "@storybook/react-vite";
import { BrowserCard } from "./BrowserCard";

// Someone else's site, so it is light in both themes.
const PAGE = `<svg xmlns="http://www.w3.org/2000/svg" width="1000" height="640" font-family="sans-serif">
<rect width="1000" height="640" fill="white"/><text x="32" y="46" font-size="22" font-weight="800" fill="royalblue">fares</text>
<rect y="70" width="1000" height="1" fill="gainsboro"/><text x="32" y="130" font-size="30" fill="darkslategray">Where to next?</text>
<g fill="none" stroke="silver"><rect x="32" y="160" width="290" height="70" rx="10"/><rect x="340" y="160" width="290" height="70" rx="10"/></g>
<g fill="darkslategray" font-size="20"><text x="46" y="206">Jakarta (CGK)</text><text x="354" y="206">Singap</text></g>
<rect x="648" y="160" width="150" height="70" rx="10" fill="royalblue"/><text x="690" y="204" font-size="20" fill="white">Search</text></svg>`;

const frame = { src: `data:image/svg+xml,${encodeURIComponent(PAGE)}`, width: 1000, height: 640 };

const noop = () => {};

const meta = {
  title: "Components/Chat/BrowserCard",
  component: BrowserCard,
  tags: ["approved"],
  parameters: { vizier: { id: "D70" } },
  args: {
    state: "working",
    host: "fares.example",
    path: "/search?from=CGK",
    frame,
    target: { x: 340, y: 160, w: 290, h: 70 },
    caption: "Typing “Singapore”",
    muted: true,
    onToggleSound: noop,
    onTakeOver: noop,
    onClose: noop,
  },
  decorators: [(Story) => <div className="w-640">{Story()}</div>],
} satisfies Meta<typeof BrowserCard>;

export default meta;
type Story = StoryObj<typeof meta>;

/** The page updates as the agent works, with its pointer and a caption. Hovering offers take over. */
export const Working: Story = {};

/** Open, with nothing happening: after the turn, before the browser closes. */
export const Idle: Story = { args: { state: "idle", tabs: 2 } };

/** Before the first picture arrives. */
export const Loading: Story = { args: { frame: undefined, target: undefined, caption: undefined } };

/** A sign-in or a human check: the page dims under what the agent needs. */
export const NeedsYou: Story = {
  args: {
    state: "waiting",
    path: "/login",
    ask: { title: "Sign in to fares.example", detail: "Member fares need an account, and the site asks you to prove you are human." },
    onDecline: noop,
  },
};

/** The same, on a device that only follows the conversation: the browser runs on another one. */
export const NeedsYouElsewhere: Story = {
  args: {
    state: "waiting",
    path: "/login",
    ask: { title: "Sign in to fares.example" },
    elsewhere: "MacBook Pro",
    frame: undefined,
    muted: undefined,
    onToggleSound: undefined,
    onTakeOver: undefined,
    onClose: undefined,
    onDecline: noop,
  },
  decorators: [(Story) => <div className="w-340">{Story()}</div>],
};

/** The person drives the page in the card: their pointer and keys go to the page. */
export const Driving: Story = {
  args: { state: "driving", path: "/login", target: undefined, onHandBack: noop, onNavigate: noop, onPageInput: noop },
};

/** The same page, driven in the larger view over the chat. Escape brings it back to the card. */
export const DrivingLarger: Story = { args: { ...Driving.args, defaultExpanded: true } };
