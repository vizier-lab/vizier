import type { Meta, StoryObj } from "@storybook/react-vite";
import { AgentPortraits } from "../AgentPortrait/AgentPortraits";
import { AgentPortrait } from "../AgentPortrait/AgentPortrait";
import { useRef, useState } from "react";
import { expect, userEvent, waitFor, within } from "storybook/test";
import { UserMenu } from "../UserMenu/UserMenu";
import { SettingsNav } from "../SettingsNav/SettingsNav";
import { AgentMenu } from "./AgentMenu";
import { ContextSidebar } from "./ContextSidebar";
import { RailFolderRow } from "./RailFolderRow";
import { Rail, folderKey, railKey, type RailApp, type RailEntry, type RailGesture, type RailAgent, type RailItem, type RailSection } from "./Rail";
import { SessionList, type SessionGroup } from "./SessionList";
import { ShellFrame } from "./ShellFrame";
import { PageBar } from "../PageBar/PageBar";
import { SidebarAgent } from "./SidebarAgent";
import { SigilProfilesProvider } from "../../lib/SigilProfiles";

const meta = {
  title: "Components/Shell/Frame",
  component: ShellFrame,
  tags: ["approved"],
  parameters: { vizier: { id: "D1", replaces: "Sidebar" }, layout: "fullscreen" },
} satisfies Meta<typeof ShellFrame>;

export default meta;
type Story = StoryObj<typeof meta>;

const AGENTS = [
  { agentId: "archivist", name: "Archivist", state: "running", href: "#archivist" },
  { agentId: "scout", name: "Scout", state: "live", href: "#scout", unread: 3 },
  { agentId: "quill", name: "Quill", state: "stopped", href: "#quill" },
  { agentId: "ledger", name: "Ledger", state: "retrying", href: "#ledger" },
  // Still being created: a busy tile, not yet a link.
  { agentId: "newcomer", name: "Newcomer", state: "starting", href: "#newcomer", pending: true },
] as const;

// The apps the person has (spec 072 frame F): one with a count, one with no driver and a draft.
const APPS: RailApp[] = [
  { kind: "app", appId: "habits", name: "Habits", icon: "square-check", href: "#habits" },
  { kind: "app", appId: "pr-board", name: "PR board", icon: "git-pull-request", href: "#pr", count: 3 },
  { kind: "app", appId: "budget", name: "Budget", icon: "wallet", href: "#budget", noDriver: true },
  { kind: "app", appId: "recipes", name: "Recipes", picture: "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 2 2'%3E%3Crect width='2' height='2' fill='%23b9791f'/%3E%3C/svg%3E", href: "#recipes" },
  { kind: "app", appId: "new", name: "Untitled app", href: "#new-app", draft: true },
];

const CREATE = [
  { id: "agent", label: "New agent", hint: "Its own memory, tools and chats", icon: "agent" as const, onSelect: () => {} },
  { id: "app", label: "New app", hint: "Describe it, an agent builds it", icon: "layout" as const, onSelect: () => {} },
];

const asTiles = (items: readonly RailItem[]): RailEntry[] => items.map((item) => ({ type: "tile", item }));

type Stored = { type: "tile"; key: string } | { type: "folder"; id: string; open: boolean; keys: string[] };

/** What the web app keeps, in miniature: the gesture applied to a list of entries. */
function arranged(entries: Stored[], g: RailGesture, nextId: () => string): Stored[] {
  const flat = entries.flatMap((e) => (e.type === "tile" ? [e.key] : e.keys));
  const pull = (list: Stored[], key: string): Stored[] =>
    list
      .map((e) => (e.type === "folder" ? { ...e, keys: e.keys.filter((k) => k !== key) } : e))
      .filter((e) => (e.type === "tile" ? e.key !== key : e.keys.length > 0));
  const idOf = (e: Stored) => (e.type === "tile" ? e.key : folderKey(e.id));
  const place = (list: Stored[], key: string, target: string, side: "before" | "after"): Stored[] => {
    const moved: Stored = key.startsWith("folder:") ? list.find((e) => idOf(e) === key)! : { type: "tile", key };
    const rest = key.startsWith("folder:") ? list.filter((e) => idOf(e) !== key) : pull(list, key);
    // A member's target is a place inside its folder.
    const inside = rest.findIndex((e) => e.type === "folder" && e.keys.includes(target));
    if (inside >= 0 && moved.type === "tile") {
      return rest.map((e, i) => {
        if (i !== inside || e.type !== "folder") return e;
        const at = e.keys.indexOf(target) + (side === "after" ? 1 : 0);
        return { ...e, keys: [...e.keys.slice(0, at), key, ...e.keys.slice(at)] };
      });
    }
    const at = rest.findIndex((e) => idOf(e) === target);
    if (at < 0) return list;
    const i = at + (side === "after" ? 1 : 0);
    return [...rest.slice(0, i), moved, ...rest.slice(i)];
  };
  if (g.kind === "reorder") return place(entries, g.key, g.target, g.place);
  if (g.kind === "step") {
    const at = flat.indexOf(g.key);
    const target = flat[at + g.by];
    return target === undefined ? entries : place(entries, g.key, target, g.by < 0 ? "before" : "after");
  }
  if (g.kind === "group") {
    const at = entries.findIndex((e) => e.type === "tile" && e.key === g.target);
    const rest = pull(entries, g.key);
    const i = rest.findIndex((e) => e.type === "tile" && e.key === g.target);
    if (at < 0 || i < 0) return entries;
    return [...rest.slice(0, i), { type: "folder", id: nextId(), open: false, keys: [g.target, g.key] }, ...rest.slice(i + 1)];
  }
  if (g.kind === "add") {
    return pull(entries, g.key).map((e) => (e.type === "folder" && folderKey(e.id) === g.folder ? { ...e, keys: [...e.keys, g.key] } : e));
  }
  if (g.kind === "leave") {
    const from = entries.find((e) => e.type === "folder" && e.keys.includes(g.key));
    if (!from || from.type !== "folder") return entries;
    return place(entries, g.key, folderKey(from.id), "after");
  }
  return entries.flatMap((e) => (e.type === "folder" && folderKey(e.id) === g.folder ? e.keys.map((key): Stored => ({ type: "tile", key })) : [e]));
}

function AppsDemo({ start, receiving }: { start?: { agents?: Stored[]; apps?: Stored[] }; receiving?: boolean }) {
  const [agentList, setAgentList] = useState<Stored[]>(start?.agents ?? AGENTS.map((a) => ({ type: "tile", key: `agent:${a.agentId}` })));
  const [appList, setAppList] = useState<Stored[]>(start?.apps ?? APPS.map((a) => ({ type: "tile", key: railKey(a) })));
  const [opened, setOpened] = useState<string[]>([]);
  const counter = useRef(0);
  const every: RailItem[] = [...AGENTS, ...APPS];
  const find = (key: string) => every.find((i) => railKey(i as RailItem) === key) as RailItem;
  const build = (list: Stored[]): RailEntry[] =>
    list.map((e) =>
      e.type === "tile"
        ? { type: "tile", item: find(e.key) }
        : { type: "folder", id: e.id, tiles: e.keys.map(find), open: opened.includes(e.id) },
    );
  const arrange = (section: RailSection, g: RailGesture) => {
    const next = (list: Stored[]) => arranged(list, g, () => `f${++counter.current}`);
    if (section === "agents") setAgentList(next);
    else setAppList(next);
  };
  return (
    <ShellFrame
      bare
      rail={
        <Rail
          homeHref="#home"
          agents={build(agentList)}
          apps={build(appList)}
          activeAppId="habits"
          onArrange={arrange}
          onToggleFolder={(id) => setOpened((o) => (o.includes(id) ? o.filter((x) => x !== id) : [...o, id]))}
          agentMenu={{ activePage: "memory", onNew: () => {}, onSelect: () => {} }}
          createChoices={CREATE}
          onImport={() => {}}
          importLabel="Import agent or app"
          receiving={receiving}
          settingsHref="#settings"
          user={<UserMenu name="admin" onSignOut={() => {}} collapsed />}
        />
      }
    >
      <div className="grid flex-1 place-items-center rounded-2xl border border-border bg-panel text-faint type-mono-xs">app</div>
    </ShellFrame>
  );
}

const SESSIONS: SessionGroup[] = [
  {
    label: "Today",
    items: [
      { key: "a", title: "vector-db-review", time: "12m", live: true, href: "#a", active: true },
      { key: "b", title: "release-notes-draft", time: "2h", href: "#b", unread: 3 },
    ],
  },
  { label: "Yesterday", items: [{ key: "c", title: "q4-spend-check", time: "18:40", href: "#c", remote: true }, { key: "d", title: "onboarding-flow", time: "11:02", href: "#d" }] },
  { label: "This week", items: [{ key: "e", title: "Request for a full overview of the memory cleanup", time: "Tue", href: "#e" }] },
];

/** The sessions with the pinned ones lifted into a Pinned group, as the WebUI does. */
function PinnableSessions() {
  const [pinned, setPinned] = useState<string[]>(["c"]);
  const all = SESSIONS.flatMap((g) => g.items);
  const groups: SessionGroup[] = [
    { label: "Pinned", icon: "pin" as const, items: all.filter((i) => pinned.includes(i.key)).map((i) => ({ ...i, pinned: true })) },
    ...SESSIONS.map((g) => ({ ...g, items: g.items.filter((i) => !pinned.includes(i.key)) })),
  ].filter((g) => g.items.length);
  return (
    <SessionList
      groups={groups.map((g) => ({ ...g, items: g.items.map((i) => ({ ...i, deletable: true, renamable: true })) }))}
      onNew={() => {}}
      onPin={(key, pin) => setPinned((keys) => (pin ? [...keys, key] : keys.filter((k) => k !== key)))}
      onDelete={() => {}}
      onRename={() => {}}
      showAll={{ label: "Show all 63", onSelect: () => {} }}
    />
  );
}

function Demo({ view, startCollapsed = false }: { view: "home" | "agent" | "settings"; startCollapsed?: boolean }) {
  const [collapsed, setCollapsed] = useState(startCollapsed);
  const rail = (
    <Rail
      homeHref="#home"
      homeActive={view === "home"}
      agents={asTiles(AGENTS)}
      apps={[]}
      activeAgentId={view === "agent" ? "archivist" : undefined}
      addHref="#new"
      settingsHref="#settings"
      settingsActive={view === "settings"}
      onSearch={() => {}}
      shortcuts={{ search: "Ctrl K", settings: "Ctrl ," }}
      sidebarToggle={view === "agent" ? { collapsed, onToggle: () => setCollapsed((c) => !c), shortcut: "Ctrl B" } : undefined}
      onToggleTheme={() => {}}
      agentMenu={{ activePage: "memory", onNew: () => {}, onSelect: () => {} }}
      user={<UserMenu name="admin" onSignOut={() => {}} collapsed />}
    />
  );
  const sidebar =
    view === "agent" ? (
      <ContextSidebar
        active="artifacts"
        counts={{ triggers: { value: 2, label: "2 need you" } }}
        facts={{ usage: "$0.03 today" }}
        hrefFor={(p) => `#${p}`}
        agent={
          <AgentMenu
            trigger={<SidebarAgent agentId="archivist" name="Archivist" state="running" detail="replying" />}
            onSelect={() => {}}
          />
        }
      >
        <PinnableSessions />
      </ContextSidebar>
    ) : view === "settings" ? (
      <SettingsNav active="profile" hrefFor={(p) => `#${p}`} />
    ) : undefined;
  return (
    <ShellFrame rail={rail} sidebar={sidebar} sidebarKey={view} collapsed={view === "agent" && collapsed}>
      <PageBar>
        <span className="truncate type-heading text-fg">vector-db-review</span>
      </PageBar>
      <div className="grid flex-1 place-items-center text-faint type-mono-xs">page</div>
    </ShellFrame>
  );
}

export const Home: Story = { args: { rail: null, children: null }, render: () => <Demo view="home" /> };
export const AgentPage: Story = { args: { rail: null, children: null }, render: () => <Demo view="agent" /> };
export const AgentPageCollapsed: Story = { args: { rail: null, children: null }, render: () => <Demo view="agent" startCollapsed /> };
export const Settings: Story = { args: { rail: null, children: null }, render: () => <Demo view="settings" /> };
export const AppsOnTheRail: Story = {
  args: { rail: null, children: null },
  render: () => <AppsDemo />,
  // A focused tile moves with Alt+↑ and Alt+↓, and says where it went — inside its own section.
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const names = () => canvas.getAllByRole("listitem").map((li) => li.querySelector("a, div")?.getAttribute("aria-label"));
    // The agents come first, then the apps: the two sections.
    await expect(names().slice(0, 5)).toEqual(["Archivist", "Scout, 3 unread", "Quill", "Ledger", "Creating Newcomer"]);
    await expect(names()[5]).toBe("Habits");
    canvas.getByRole("link", { name: "Habits" }).focus();
    await userEvent.keyboard("{Alt>}{ArrowDown}{/Alt}");
    await expect(names()[6]).toBe("Habits");
    await expect(canvas.getByRole("status")).toHaveTextContent("Habits moved down");
    await userEvent.keyboard("{Alt>}{ArrowUp}{/Alt}");
    await expect(names()[5]).toBe("Habits");
  },
};

const PICTURE = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 8 8'%3E%3Crect width='8' height='8' fill='%236aa7d8'/%3E%3Crect y='5' width='8' height='3' fill='%233d7a5a'/%3E%3C/svg%3E";
const FACES: RailAgent[] = [
  { agentId: "archivist", name: "Archivist", state: "live", href: "#archivist" },
  { agentId: "scout", name: "Scout", state: "live", href: "#scout" },
  { agentId: "quill", name: "Quill", state: "stopped", href: "#quill", imageSrc: PICTURE },
];

/** The open tile is held down, whatever its face: a plain one is its dots in the well, a colored one or a picture gets smaller so the well shows around it. */
export const OpenFaces: Story = {
  args: { rail: null, children: null },
  render: () => (
    <SigilProfilesProvider profiles={{ scout: { color: "blue" } }}>
      <div className="flex h-360">
        {["archivist", "scout", "quill"].map((open) => (
          <Rail key={open} homeHref="#home" agents={asTiles(FACES)} apps={[]} activeAgentId={open} settingsHref="#settings" user={null} />
        ))}
      </div>
    </SigilProfilesProvider>
  ),
};

/** Rest on a face for the agent's portrait; the next face swaps it at once. */
export const Portraits: Story = {
  args: { rail: null, children: null },
  render: () => (
    <SigilProfilesProvider profiles={{ scout: { color: "blue" } }}>
      <AgentPortraits cardFor={(id) => { const f = FACES.find((x) => x.agentId === id); return f && <AgentPortrait agentId={id} name={f.name} imageSrc={f.imageSrc} description="Looks things up and writes down what it finds." model="anthropic/claude-sonnet-5-6" />; }}>
      <div className="flex h-560">
        <Rail
          homeHref="#home"
          agents={asTiles(FACES)}
          apps={[]}
          activeAgentId="archivist"
          settingsHref="#settings"
          user={null}
        />
      </div>
      </AgentPortraits>
    </SigilProfilesProvider>
  ),
};

/** Quill is fetching a model: its dots flicker over its face, and it still opens. */
export const AgentGettingReady: Story = {
  args: { rail: null, children: null },
  render: () => (
    <div className="flex h-360">
      <Rail homeHref="#home" agents={asTiles([FACES[0]!, { agentId: "quill", name: "Quill", state: "live", href: "#quill", busy: true }, { agentId: "ledger", name: "Ledger", state: "starting", href: "#ledger", imageSrc: PICTURE, busy: true }])} apps={[]} settingsHref="#settings" user={null} />
    </div>
  ),
};

/** An agent is made: its tile flickers until it exists, then its face arrives, once. */
function MakingDemo() {
  const [made, setMade] = useState(false);
  const agent: RailItem = made ? { agentId: "quill", name: "Quill", state: "live", href: "#quill", imageSrc: PICTURE } : { agentId: "quill", name: "Quill", state: "starting", href: "#quill", pending: true };
  return (
    <div className="flex h-360">
      <Rail homeHref="#home" agents={asTiles([FACES[0]!, agent])} apps={[]} settingsHref="#settings" user={null} />
      <button type="button" onClick={() => setMade((m) => !m)} className="m-24 self-start type-small text-fg">
        {made ? "Make it again" : "It is made"}
      </button>
    </div>
  );
}
export const AgentMade: Story = {
  args: { rail: null, children: null },
  render: () => <MakingDemo />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const arriving = () => canvasElement.querySelectorAll(".face-dots").length;
    await expect(canvas.getByLabelText("Creating Quill")).toHaveAttribute("aria-busy", "true");
    await expect(arriving()).toBe(0);
    await userEvent.click(canvas.getByRole("button", { name: "It is made" }));
    // Only the new one: the agent that was already there keeps still.
    await waitFor(() => expect(arriving()).toBe(1));
    await expect(canvas.getByRole("link", { name: "Quill" }).querySelector(".face-dots")).not.toBeNull();
  },
};

const tile = (key: string): Stored => ({ type: "tile", key });

/** A folder closed: the first tiles drawn small, and the count of what is in it. Drag a tile onto another to make one, or onto a folder to add to it. */
export const FoldersAtRest: Story = {
  args: { rail: null, children: null },
  render: () => (
    <AppsDemo
      start={{
        agents: [
          { type: "folder", id: "f1", open: false, keys: ["agent:scout", "agent:quill", "agent:ledger"] },
          tile("agent:archivist"),
          tile("agent:newcomer"),
        ],
        apps: [{ type: "folder", id: "f2", open: false, keys: ["app:habits", "app:pr-board"] }, tile("app:budget"), tile("app:new")],
      }}
    />
  ),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    // The unread of everything inside, on the folder, and a name that says what it holds.
    await expect(canvas.getByRole("button", { name: "3 agents, 3 unread" })).toBeVisible();
    await expect(canvas.getByRole("button", { name: "2 apps, 3 unread" })).toBeVisible();
  },
};

/** Opening a folder shows its tiles in a container under the same column; the folder icon on top, a tile like the others, closes it again. */
export const FolderOpen: Story = {
  args: { rail: null, children: null },
  render: () => (
    <AppsDemo
      start={{
        agents: [{ type: "folder", id: "f1", open: false, keys: ["agent:scout", "agent:quill", "agent:ledger"] }, tile("agent:archivist")],
        apps: [tile("app:habits")],
      }}
    />
  ),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await userEvent.click(canvas.getByRole("button", { name: "3 agents, 3 unread" }));
    await expect(canvas.getByRole("button", { name: "Close folder, 3 agents" })).toHaveAttribute("aria-expanded", "true");
    await expect(canvas.getByRole("link", { name: "Quill" })).toBeVisible();
    await userEvent.click(canvas.getByRole("button", { name: "Close folder, 3 agents" }));
    await expect(canvas.queryByRole("link", { name: "Quill" })).toBeNull();
  },
};

/** The right click on a folder: Ungroup. */
export const FolderMenu: Story = {
  args: { rail: null, children: null },
  render: () => (
    <AppsDemo start={{ agents: [{ type: "folder", id: "f1", open: false, keys: ["agent:scout", "agent:quill"] }, tile("agent:archivist")] }} />
  ),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await userEvent.pointer({ keys: "[MouseRight]", target: canvas.getByRole("button", { name: "2 agents, 3 unread" }) });
    await userEvent.click(await within(document.body).findByRole("menuitem", { name: "Ungroup" }));
    await expect(canvas.getByRole("link", { name: "Quill" })).toBeVisible();
  },
};

/** The shared "+" opens a dialog, not a menu. */
export const CreateDialog: Story = {
  args: { rail: null, children: null },
  render: () => <AppsDemo />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await userEvent.click(canvas.getByRole("button", { name: "Create" }));
    const dialog = await canvas.findByRole("dialog");
    await expect(dialog).toHaveTextContent("New agent");
    await expect(dialog).toHaveTextContent("New app");
  },
};

/** A file held over the rail lights Import, the tile that would take it, not the "+". */
export const FileOverTheRail: Story = { args: { rail: null, children: null }, render: () => <AppsDemo receiving /> };

/** The agent card of someone else's agent: the person's level beside its name, explained on hover. */
export const SharedAgentCard: Story = {
  args: { rail: null, children: null },
  render: () => (
    <div className="w-260 p-16">
      <SidebarAgent
        agentId="atlas"
        name="Atlas"
        state="running"
        level="Collaborator"
        levelDescription="You can chat and read its memory, files and tasks."
      />
    </div>
  ),
};

function PhoneFolder() {
  const [open, setOpen] = useState(false);
  return (
    <div className="flex w-360 flex-col gap-2 p-12">
      <RailFolderRow label="3 agents" count={3} open={open} onToggle={() => setOpen((o) => !o)}>
        {["Scout", "Quill", "Ledger"].map((name) => (
          <div key={name} className="flex h-44 items-center rounded-lg px-12 type-body-strong">
            {name}
          </div>
        ))}
      </RailFolderRow>
    </div>
  );
}

/** A folder on a phone's lists: a row that opens to show what is inside, and carries the unread while closed. */
export const PhoneFolderGroup: Story = {
  args: { rail: null, children: null },
  render: () => <PhoneFolder />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const row = canvas.getByRole("button", { name: /3 agents/ });
    await expect(row).toHaveAttribute("aria-expanded", "false");
    await userEvent.click(row);
    await expect(row).toHaveAttribute("aria-expanded", "true");
    await expect(canvas.getByText("Quill")).toBeVisible();
  },
};
