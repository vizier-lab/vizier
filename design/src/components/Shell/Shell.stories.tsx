import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, userEvent, within } from "storybook/test";
import { UserMenu } from "../UserMenu/UserMenu";
import { SettingsNav } from "../SettingsNav/SettingsNav";
import { AgentMenu } from "./AgentMenu";
import { ContextSidebar } from "./ContextSidebar";
import { Rail, railKey, type RailApp } from "./Rail";
import { SessionList, type SessionGroup } from "./SessionList";
import { ShellFrame } from "./ShellFrame";
import { SidebarAgent } from "./SidebarAgent";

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
  { kind: "app", appId: "new", name: "Untitled app", href: "#new-app", draft: true },
];

const CREATE = [
  { id: "agent", label: "New agent", hint: "Its own memory, tools and chats", icon: "agent" as const, onSelect: () => {} },
  { id: "app", label: "New app", hint: "Describe it, an agent builds it", icon: "layout" as const, onSelect: () => {} },
];

function AppsDemo() {
  const [agentKeys, setAgentKeys] = useState(AGENTS.map((a) => `agent:${a.agentId}`));
  const [appKeys, setAppKeys] = useState(APPS.map(railKey));
  const agents = agentKeys
    .map((key) => AGENTS.find((a) => `agent:${a.agentId}` === key))
    .filter((a): a is (typeof AGENTS)[number] => !!a);
  const apps = appKeys.map((key) => APPS.find((a) => railKey(a) === key)!).filter(Boolean);
  return (
    <ShellFrame
      bare
      rail={
        <Rail
          homeHref="#home"
          agents={[...agents]}
          apps={apps}
          activeAppId="habits"
          onReorder={(section, keys) => (section === "agents" ? setAgentKeys(keys) : setAppKeys(keys))}
          createChoices={CREATE}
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
  { label: "Yesterday", items: [{ key: "c", title: "q4-spend-check", time: "18:40", href: "#c" }, { key: "d", title: "onboarding-flow", time: "11:02", href: "#d" }] },
  { label: "This week", items: [{ key: "e", title: "memory-cleanup", time: "Tue", href: "#e" }] },
];

const PROJECTS = [
  {
    name: "vizier",
    folder: "vizier",
    available: true,
    shell: true,
    sessions: [
      { title: "Investigate the parser", live: true },
      { title: "Release notes", live: false },
    ],
  },
  { name: "design", folder: "design", available: false, shell: false, sessions: [] },
];

/** The Projects section a person sees above Sessions (spec 040): rows, folder, availability, sessions. */
function ProjectsAboveSessions() {
  return (
    <section aria-label="Projects" className="flex flex-col gap-8">
      <div className="flex items-center justify-between gap-8 px-8">
        <span className="type-mono-xs text-faint">Projects</span>
        <span className="type-mono-xs text-muted">Open a Project</span>
      </div>
      <div className="flex flex-col gap-10">
        {PROJECTS.map((project) => (
          <div key={project.name} className="flex flex-col gap-4">
            <div className="flex items-center gap-6 px-8">
              <span className="type-small text-fg">{project.name}</span>
              {!project.available && <span className="type-mono-xs text-failed">unavailable</span>}
              {!project.shell && <span className="type-mono-xs text-faint">shell off</span>}
              <span className="ml-auto type-mono-xs text-faint">{project.sessions.length}</span>
            </div>
            <span className="px-8 type-mono-xs text-faint">{project.folder}</span>
            <div className="flex flex-col gap-2 pl-16">
              {project.sessions.length === 0 ? (
                <p className="type-small text-faint">No sessions yet.</p>
              ) : (
                project.sessions.map((session) => (
                  <span key={session.title} className="flex items-center gap-6 px-6 py-4 type-small text-muted">
                    {session.live && <span aria-label="Running" className="size-6 rounded-pill bg-live" />}
                    {session.title}
                  </span>
                ))
              )}
            </div>
          </div>
        ))}
      </div>
    </section>
  );
}

function Demo({ view, projects = false, startCollapsed = false }: { view: "home" | "agent" | "settings"; projects?: boolean; startCollapsed?: boolean }) {
  const [collapsed, setCollapsed] = useState(startCollapsed);
  const rail = (
    <Rail
      homeHref="#home"
      homeActive={view === "home"}
      agents={[...AGENTS]}
      apps={[]}
      activeAgentId={view === "agent" ? "archivist" : undefined}
      addHref="#new"
      settingsHref="#settings"
      settingsActive={view === "settings"}
      onToggleTheme={() => {}}
      agentMenu={{ activePage: "memory", onNew: () => {}, onSelect: () => {} }}
      sidebarToggle={view === "agent" ? { collapsed, onToggle: () => setCollapsed((c) => !c), shortcut: "Ctrl B" } : undefined}
      user={<UserMenu name="admin" onSignOut={() => {}} collapsed />}
    />
  );
  const sidebar =
    view === "agent" ? (
      <ContextSidebar
        active="memory"
        counts={{ triggers: { value: 2, label: "2 need you" } }}
        hrefFor={(p) => `#${p}`}
        agent={
          <AgentMenu
            trigger={<SidebarAgent agentId="archivist" name="Archivist" state="running" detail="replying" />}
            onSelect={() => {}}
            onSwitchAgent={() => {}}
            switchShortcut="Ctrl K"
          />
        }
      >
        {projects && <ProjectsAboveSessions />}
        <SessionList groups={SESSIONS} onNew={() => {}} showAll={{ label: "Show all 63", onSelect: () => {} }} />
      </ContextSidebar>
    ) : view === "settings" ? (
      <SettingsNav active="profile" hrefFor={(p) => `#${p}`} />
    ) : undefined;
  return (
    <ShellFrame rail={rail} sidebar={sidebar} sidebarKey={view} collapsed={view === "agent" && collapsed}>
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
    await expect(canvas.getByRole("status")).toHaveTextContent("Habits moved to place 2 of 4");
    await userEvent.keyboard("{Alt>}{ArrowUp}{/Alt}");
    await expect(names()[5]).toBe("Habits");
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
export const ProjectsAboveSessionsStory: Story = {
  args: { rail: null, children: null },
  render: () => <Demo view="agent" projects />,
};
