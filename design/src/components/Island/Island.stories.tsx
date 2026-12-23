import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState, type ReactNode } from "react";
import { expect, userEvent, within } from "storybook/test";
import { AgentReply } from "../AgentReply/AgentReply";
import { Button } from "../Button/Button";
import { Composer } from "../Composer/Composer";
import { Menu } from "../Menu/Menu";
import { MenuItem } from "../MenuItem/MenuItem";
import {
  Island,
  IslandActivity,
  IslandAsk,
  IslandHead,
  IslandStop,
  IslandTool,
  SharedItem,
  SharedItems,
  ShareChoice,
  ShareChoices,
  ShareScreenChoice,
  SystemPermission,
  WindowRequest,
} from "./Island";

const meta = {
  title: "Components/Companion/Island",
  component: Island,
  tags: ["approved"],
  parameters: { vizier: { id: "D73" } },
} satisfies Meta<typeof Island>;

export default meta;
type Story = StoryObj<typeof meta>;

const noop = () => {};
const linus = { agentId: "linus", name: "linus" };
const close = <IslandTool icon="close" label="End companion mode (Esc)" />;
const hide = <IslandTool icon="close" label="Hide. linus keeps working" />;

function Box({ busy, talk = true, where }: { busy?: boolean; talk?: boolean; where?: string }) {
  const [value, setValue] = useState("");
  return (
    <Composer
      bare
      agentName="linus"
      value={value}
      onValueChange={setValue}
      onSend={noop}
      onStop={noop}
      busy={busy}
      onTalk={talk ? noop : undefined}
      skills={[{ name: "tidy", description: "Put a sheet in order" }]}
      context={{ used: 38000, window: 200000 }}
      beforeTools={<IslandTool icon="app-window" label="Share a window" />}
      beforeSend={where && <span className="mr-8 type-mono-xs text-faint">{where}</span>}
    />
  );
}

/** Summoned: who, about what, what it can see, and the message box. */
export const Ready: Story = {
  render: () => (
    <Island>
      <IslandHead agent={linus} about="Freezing the header row" onPick={noop}>
        {close}
      </IslandHead>
      <SharedItems>
        <SharedItem name="Budget.xlsx" onStop={noop} />
        <SharedItem name="A window with a very long name that does not fit beside the others in one line.docx" onStop={noop} />
      </SharedItems>
      <Box where="work.example.com" />
    </Island>
  ),
};

/** Another agent starts a new chat. The menu takes up room, since the window is only as large as the island. */
export const Picking: Story = {
  render: () => (
    <Island>
      <IslandHead agent={linus} about="New chat" onPick={noop} picking>
        {close}
      </IslandHead>
      <Menu aria-label="Agents">
        <MenuItem role="menuitemradio" selected label="linus" />
        <MenuItem role="menuitemradio" label="edi" />
        <p className="px-8 pt-4 pb-2 type-small text-faint">Another agent starts a new chat</p>
      </Menu>
      <SharedItems />
      <Box />
    </Island>
  ),
};

function Choosing() {
  const [chosen, setChosen] = useState<string[]>(["Budget.xlsx"]);
  const toggle = (name: string) => (on: boolean) =>
    setChosen((all) => (name === "screen" ? (on ? ["screen"] : []) : on ? [...all.filter((n) => n !== "screen"), name] : all.filter((n) => n !== name)));
  return (
    <Island>
      <IslandHead agent={linus} title="What can linus see?">
        {close}
      </IslandHead>
      <ShareChoices>
        {["Budget.xlsx", "Inbox", "Terminal", "Design notes"].map((name, i) => (
          <ShareChoice key={name} name={name} picture={i === 1 ? undefined : null} chosen={chosen.includes(name)} onChosenChange={toggle(name)} />
        ))}
      </ShareChoices>
      <ShareScreenChoice chosen={chosen.includes("screen")} onChosenChange={toggle("screen")} />
      <div className="flex items-center gap-8">
        <Button variant="primary" disabled={!chosen.length}>
          Share
        </Button>
        <Button variant="ghost">Cancel</Button>
        <span className="ml-auto type-small text-faint">Minimised windows and Vizier aren't listed</span>
      </div>
    </Island>
  );
}

/** Nothing is seen before it is chosen here. The entire screen replaces single windows. */
export const Choose: Story = {
  render: () => <Choosing />,
  play: async ({ canvasElement }) => {
    const c = within(canvasElement);
    await userEvent.click(c.getByRole("checkbox", { name: /entire screen/i }));
    await expect(c.getByRole("checkbox", { name: "Budget.xlsx" })).toHaveAttribute("aria-checked", "false");
  },
};

const mini = (words: ReactNode, borrowed?: boolean) => (
  <Island mini>
    <IslandHead agent={linus} live title="" className="contents" />
    <IslandActivity borrowed={borrowed}>{words}</IslandActivity>
    <IslandStop onClick={noop} />
    <IslandTool icon="chevron-down" label="Open the reply" />
    {hide}
  </Island>
);

/** Working: one line with Stop. The chevron opens it to add something. */
export const Working: Story = {
  render: () => (
    <div className="flex flex-col gap-24">
      {mini("Reading Budget.xlsx")}
      {mini("Using your mouse. Move it to take over", true)}
      <Island>
        <IslandHead agent={linus} live>
          <IslandTool icon="chevron-down" label="Collapse to one line" className="rotate-180" />
          {hide}
        </IslandHead>
        <IslandActivity>Typing into Total</IslandActivity>
        <Box busy />
      </Island>
    </div>
  ),
};

/** The reply reads as in a chat. Where a mark was drawn, the agent can also do it. */
export const Replied: Story = {
  render: () => (
    <Island>
      <IslandHead agent={linus}>{close}</IslandHead>
      <AgentReply>
        Open <b>View</b>, then <b>Freeze top row</b>. I've marked where to start.
      </AgentReply>
      <div className="flex gap-8">
        <Button size="sm">Do it for me</Button>
        <Button size="sm" variant="ghost">
          Open in chat
        </Button>
      </div>
      <Box />
    </Island>
  ),
};

/** What the agent asks, one at a time. */
export const Asks: Story = {
  render: () => {
    const ask = (body: ReactNode, waiting = "waiting for you") => (
      <Island>
        <IslandHead agent={linus} waiting={waiting}>
          {close}
        </IslandHead>
        {body}
      </Island>
    );
    return (
      <div className="flex flex-col gap-24">
        {ask(
          <IslandAsk
            title="Let linus click and type?"
            yes={{ label: "Allow this session", onClick: noop }}
            no={{ label: "Just show me", onClick: noop }}
          >
            Only in what you share, until you end companion mode. It still asks before sending or deleting.
          </IslandAsk>,
        )}
        {ask(
          <IslandAsk title="Delete “Empty rows”?" yes={{ label: "Delete", danger: true, onClick: noop }} no={{ label: "Don't", onClick: noop }}>
            In Budget.xlsx.
          </IslandAsk>,
        )}
        {ask(
          <IslandAsk
            title="Lend linus your mouse and keyboard?"
            yes={{ label: "Lend this session", onClick: noop }}
            no={{ label: "I'll do it myself", onClick: noop }}
          >
            linus uses them for a moment at a time and gives them back. Move the mouse or press a key to take over.
          </IslandAsk>,
        )}
        {ask(
          <IslandAsk title="Click View for me" no={{ label: "Skip this step", onClick: noop }} other={{ label: "Stop", onClick: noop }}>
            linus goes on once it's done.
          </IslandAsk>,
          "needs you",
        )}
      </div>
    );
  },
};

/** In a chat, before companion mode is on. */
export const Request: Story = {
  render: () => (
    <div className="flex w-540 max-w-full flex-col gap-16">
      <WindowRequest agent={linus} reason="I'd like to see the spreadsheet you mean, to find why the total is off." onChoose={noop} onDecline={noop} />
      <WindowRequest agent={linus} reason="I'd like to see the spreadsheet you mean, to find why the total is off." outcome="Not shared." />
    </div>
  ),
};

/** macOS asks for two permissions before anything can be read. */
export const Permissions: Story = {
  render: () => (
    <Island>
      <IslandHead agent={linus}>{close}</IslandHead>
      <IslandAsk title="Vizier needs permission from macOS">Turn on Vizier in each place, then come back. macOS may ask you to reopen Vizier.</IslandAsk>
      <SystemPermission name="Accessibility" detail="Read windows, point, click and type" allowed={false} onOpen={noop} />
      <SystemPermission name="Screen recording" detail="See pictures of windows" allowed onOpen={noop} />
    </Island>
  ),
};
