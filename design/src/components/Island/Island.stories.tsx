import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState, type ReactNode } from "react";
import { expect, userEvent, within } from "storybook/test";
import { SigilProfilesProvider } from "../../lib/SigilProfiles";
import { Icon } from "../../icons/Icon";
import { ActivityTrail } from "../ActivityTrail/ActivityTrail";
import { AgentName } from "../AgentName/AgentName";
import { AgentReply } from "../AgentReply/AgentReply";
import { Button } from "../Button/Button";
import { Composer, type ComposerOpened } from "../Composer/Composer";
import { ConversationRow } from "../ConversationRow/ConversationRow";
import { EffortControl } from "../EffortControl/EffortControl";
import { ListItem } from "../ListItem/ListItem";
import { Menu } from "../Menu/Menu";
import { MenuItem } from "../MenuItem/MenuItem";
import { ProviderLogo } from "../ProviderLogo/ProviderLogo";
import { Picker } from "../Picker/Picker";
import { Sigil } from "../../brand/Sigil/Sigil";
import {
  Island,
  IslandAsk,
  IslandBorrowed,
  IslandHead,
  IslandList,
  IslandModel,
  IslandModels,
  IslandOff,
  IslandRule,
  IslandSaid,
  IslandTool,
  SharedTool,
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
const fresh = <IslandTool icon="plus" label="New chat" />;
const chat = <IslandTool icon="external" label="Open in chat" />;
const close = <IslandTool icon="close" label="End companion mode (Esc)" />;
const back = <IslandTool icon="close" label="Back (Esc)" />;
const hide = <IslandTool icon="close" label="Hide. linus keeps working" />;

function Head({ busy, open }: { busy?: boolean; open?: "agents" | "conversations" | "models" }) {
  return (
    <IslandHead
      agent={linus}
      live={busy}
      about="Freezing the header row"
      onPick={busy ? undefined : noop}
      picking={open === "agents"}
      onAbout={busy ? undefined : noop}
      aboutOpen={open === "conversations"}
    >
      {!busy && fresh}
      {chat}
      {busy ? hide : open ? back : close}
    </IslandHead>
  );
}

function Box({ busy, shared = "Budget.xlsx", more, screen, model = "claude-sonnet-5.6", level, unavailable, opened, onModel = noop }: { opened?: ComposerOpened; onModel?: () => void; level?: string; busy?: boolean; shared?: string; more?: number; screen?: boolean; model?: string; unavailable?: boolean }) {
  const [value, setValue] = useState("");
  return (
    <Composer
      bare
      agentId="linus"
      agentName="linus"
      value={value}
      onValueChange={setValue}
      onSend={noop}
      onStop={noop}
      busy={busy}
      onTalk={noop}
      onAttach={noop}
      onMic={noop}
      spoken={{ on: false, onChange: noop }}
      opened={opened}
      skills={[{ name: "tidy", description: "Put a sheet in order" }]}
      context={{ used: 38000, window: 200000 }}
      beforeTools={<SharedTool name={shared} more={more} screen={screen} onClick={noop} />}
      beforeSend={<IslandModel name={model} level={level} context={{ used: 38000, window: 200000 }} unavailable={unavailable} disabled={busy} open={!!opened} onClick={onModel} />}
    />
  );
}

/** Ready to ask: the agent and the conversation above, what it can see and its model below. */
export const Ready: Story = {
  render: () => (
    <div className="flex flex-col gap-24">
      <Island>
        <Head />
        <Box more={1} level="High" />
      </Island>
      <Island>
        <IslandHead agent={linus} about="A conversation with a title far too long to fit beside the name of the agent and the buttons" onPick={noop} onAbout={noop}>
          {fresh}
          {chat}
          {close}
        </IslandHead>
        <Box shared="A window with a very long name.docx" more={3} model="a-model-with-a-name-that-does-not-fit-here" />
      </Island>
      <Island>
        <Head />
        <Box shared="Entire screen" screen model="qwen3-vl:8b" unavailable />
      </Island>
    </div>
  ),
  play: async ({ canvasElement }) => {
    // However long the names are, the button that sends stays at the end of the tools' line.
    for (const island of within(canvasElement).getAllByRole("region", { name: "Companion" })) {
      const box = (name: RegExp) => within(island).getByRole("button", { name }).getBoundingClientRect();
      const [send, model] = [box(/start live voice/i), box(/^model:/i)];
      await expect(send.left).toBeGreaterThanOrEqual(model.right);
      await expect(send.top).toBeLessThan(model.bottom);
      await expect(send.right).toBeLessThanOrEqual(island.getBoundingClientRect().right - 14);
    }
  },
};

/** Another agent starts a new chat. Lists take the message box's place, since the window is only as large as the island. */
export const Picking: Story = {
  render: () => (
    <Island>
      <Head open="agents" />
      <Menu aria-label="Agents">
        <MenuItem role="menuitemradio" selected label="linus" />
        <MenuItem role="menuitemradio" label="edi" />
        <p className="px-8 pt-4 pb-2 type-small text-faint">Another agent starts a new chat, and you choose again what it can see</p>
      </Menu>
    </Island>
  ),
};

const TITLES = ["Freezing the header row", "Why the total is off", "Monthly budget template", "Sorting mail from the bank", "Renaming photos by date", "Invoice for Rina", "Notes from Friday", "A reply to the landlord"];

function Switching() {
  const [query, setQuery] = useState("");
  const items = TITLES.filter((t) => t.toLowerCase().includes(query.toLowerCase()));
  const part = (label: string, from: number, to: number) => ({ label, items: items.filter((t) => TITLES.indexOf(t) >= from && TITLES.indexOf(t) < to) });
  return (
    <Island>
      <Head open="conversations" />
      <IslandList>
        <Picker<string>
          fill
          label="Conversations"
          itemHeight={52}
          search={{ placeholder: "Search conversations with linus", value: query, onChange: setQuery, total: TITLES.length }}
          sections={[part("Today", 0, 2), part("Yesterday", 2, 4), part("Older", 4, 9)]}
          getKey={(t) => t}
          renderItem={(t, { query: q }) => <ConversationRow kind="webui" title={t} query={q} place="WebUI" time="14:02" selected={t === TITLES[0]} />}
          onSelect={noop}
          empty="No conversation matched. Try another word."
        />
      </IslandList>
    </Island>
  );
}

/** The conversation's title opens the agent's chats. */
export const Conversations: Story = {
  render: () => <Switching />,
  play: async ({ canvasElement }) => {
    const c = within(canvasElement);
    await userEvent.type(c.getByRole("combobox"), "zzz");
    await expect(c.getByText(/no conversation matched/i)).toBeVisible();
    await userEvent.clear(c.getByRole("combobox"));
  },
};

const MODELS: Record<string, string[]> = {
  anthropic: ["Claude Opus 5.6", "Claude Sonnet 5.6", "Claude Haiku 5.5"],
  openrouter: ["DeepSeek V4.1 Flash Uncensored", "DeepSeek V4.1", "GLM 5", "Llama 4 Maverick", "Qwen 3.5 235B", "Mistral Large 3", "Kimi K3"],
  ollama: ["qwen3-vl:8b"],
};
const PROVIDERS = [["openrouter", "OpenRouter"], ["anthropic", "Anthropic"], ["ollama", "Ollama"]];

function ChoosingModel() {
  const [open, setOpen] = useState(true);
  const [query, setQuery] = useState("");
  const [provider, setProvider] = useState("openrouter");
  const [model, setModel] = useState(MODELS.openrouter[0]);
  const [effort, setEffort] = useState("high");
  const items = query ? Object.values(MODELS).flat().filter((m) => m.toLowerCase().includes(query.toLowerCase())) : MODELS[provider];
  const list = (
    <IslandModels several>
      <Picker<string>
        fill
        label="Chat model"
        itemHeight={36}
        search={{ placeholder: "Search 11 models", value: query, onChange: setQuery, autoFocus: true }}
        rail={{
          across: true,
          label: "Providers",
          items: PROVIDERS.map(([id, label]) => ({ id, label, icon: <ProviderLogo provider={id} name={label} size="sm" /> })),
          value: query ? undefined : provider,
          onChange: setProvider,
        }}
        sections={[{ items }]}
        selectedKey={model}
        getKey={(m) => m}
        renderItem={(m) => (
          <>
            <span className="min-w-0 flex-1 truncate type-ui text-fg">{m}</span>
            {m === model && <Icon name="check" size={14} />}
          </>
        )}
        onSelect={setModel}
        empty="No matching models."
        footer={
          <EffortControl
            levels={["Low", "Medium", "High", "Max"].map((label) => ({ value: label.toLowerCase(), label }))}
            value={effort}
            onChange={setEffort}
            onReset={noop}
          />
        }
      />
    </IslandModels>
  );
  return (
    <Island>
      <Head open={open ? "models" : undefined} />
      <Box shared="A window with a very long name.docx" model={model} level="High" opened={open ? { content: list, onClose: () => setOpen(false) } : undefined} onModel={() => setOpen((o) => !o)} />
    </Island>
  );
}

/** The models open under the message box, so what is being written stays in sight. */
export const Models: Story = {
  render: () => <ChoosingModel />,
  play: async ({ canvasElement }) => {
    const c = within(canvasElement);
    await userEvent.click(c.getByRole("tab", { name: "Anthropic" }));
    await userEvent.click(c.getByRole("option", { name: "Claude Opus 5.6" }));
    await expect(c.getByRole("button", { name: /^model: claude opus 5\.6/i })).toBeVisible();
    await expect(c.getByRole("textbox", { name: "Message linus" })).toBeVisible();
  },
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
          {chosen[0] === "screen" ? "Share entire screen" : !chosen.length ? "Choose what to share" : chosen.length === 1 ? `Share ${chosen[0]}` : `Share ${chosen.length} windows`}
        </Button>
        <span className="ml-auto type-small text-faint">Open windows only. Vizier isn't listed.</span>
      </div>
    </Island>
  );
}

/** Where the island opens: there is no message box before something is shared. The entire screen replaces single windows. */
export const Choose: Story = {
  render: () => <Choosing />,
  play: async ({ canvasElement }) => {
    const c = within(canvasElement);
    await userEvent.click(c.getByRole("checkbox", { name: /entire screen/i }));
    await expect(c.getByRole("checkbox", { name: "Budget.xlsx" })).toHaveAttribute("aria-checked", "false");
  },
};

/** The chat's activity trail, as the island draws it too. */
const work = (live: boolean) => (
  <ActivityTrail
    state={live ? "live" : "done"}
    agentId={linus.agentId}
    agentName={<AgentName agentId={linus.agentId}>{linus.name}</AgentName>}
    title={live ? "Reading Budget.xlsx" : "worked"}
    counts="4.5s"
    tools={<Icon name="companion" size={13} />}
    defaultExpanded={false}
  />
);

/** Working: the trail says what it does, with Stop in Send's place. The rest of the first line waits. */
export const Working: Story = {
  render: () => (
    <div className="flex flex-col gap-24">
      {[false, true].map((borrowed) => (
        <Island key={String(borrowed)}>
          <Head busy />
          <IslandSaid>How do I keep the header row in view?</IslandSaid>
          {work(true)}
          {borrowed && <IslandBorrowed />}
          <IslandRule />
          <Box busy />
        </Island>
      ))}
    </div>
  ),
};

/** Steered: what was said while it works joins the message it adds to; one it has not read yet waits below the work. */
export const Steered: Story = {
  render: () => (
    <Island>
      <Head busy />
      <IslandSaid>How do I keep the header row in view?</IslandSaid>
      <IslandSaid>Do the same on the other sheets</IslandSaid>
      {work(true)}
      <IslandSaid waiting={{ sending: true }}>And make it bold</IslandSaid>
      <IslandSaid waiting={{ onSendNow: () => {} }}>Then save a copy</IslandSaid>
      <IslandRule />
      <Box busy />
    </Island>
  ),
};

/** The reply reads as in a chat. Where a mark was drawn, the agent can also do it. */
export const Replied: Story = {
  render: () => (
    <Island>
      <Head />
      <IslandSaid>How do I keep the header row in view?</IslandSaid>
      {work(false)}
      <AgentReply>
        Open <b>View</b>, then <b>Freeze top row</b>. I've marked where to start.
      </AgentReply>
      <div>
        <Button size="sm">Do it for me</Button>
      </div>
      <IslandRule />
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

/** Opened from the tray or its shortcut with no chat open: the agents that can be asked. */
export const WhichAgent: Story = {
  render: () => (
    <Island>
      <div className="flex items-center gap-8">
        <h2 className="min-w-0 flex-1 truncate type-body-strong">Open Companion with</h2>
        {close}
      </div>
      <IslandList>
        <Picker<string>
          fill
          label="Agents"
          search={{ placeholder: "Pick an agent", value: "", onChange: noop }}
          sections={[{ items: ["linus", "pele", "gutenberg"] }]}
          getKey={(a) => a}
          renderItem={(a) => <ListItem shape="bare" className="w-full" leading={<Sigil agentId={a} size="xs" />} title={a} />}
          onSelect={noop}
        />
      </IslandList>
    </Island>
  ),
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

/** Opened while Companion is switched off. */
export const Off: Story = {
  render: () => (
    <div className="flex flex-col gap-24">
      <Island>
        <IslandOff onTurnOn={noop} onSettings={noop} onClose={noop} />
      </Island>
      <Island>
        <IslandOff onTurnOn={noop} onSettings={noop} onClose={noop} error="The settings could not be saved: the disk is full" />
      </Island>
    </div>
  ),
};

/** While the message is written the edge is in the agent's color, as in the chat's composer. */
export const FocusInAgentColor: Story = {
  render: () => (
    <Island agentId="ledger">
      <IslandHead agent={{ agentId: "ledger", name: "Ledger" }}>{close}</IslandHead>
      <textarea aria-label="Message" className="resize-none bg-transparent outline-none" />
    </Island>
  ),
  decorators: [(Story) => <SigilProfilesProvider profiles={{ ledger: { color: "blue" } }}>{Story()}</SigilProfilesProvider>],
  play: async ({ canvasElement }) => {
    const island = within(canvasElement).getByRole("region", { name: "Companion" });
    await userEvent.click(within(canvasElement).getByLabelText("Message"));
    const name = within(canvasElement).getAllByText("Ledger")[0];
    expect(getComputedStyle(island).borderTopColor).toBe(getComputedStyle(name).color);
  },
};
