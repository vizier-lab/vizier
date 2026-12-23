import type { Meta, StoryObj } from "@storybook/react-vite";
import { StateGrid, statePseudo } from "../../stories/StateGrid";
import { AccountsMenuSection, UserMenu, type UserMenuAccounts } from "./UserMenu";
import { Menu } from "../Menu/Menu";

const meta = {
  title: "Components/Shell/UserMenu",
  component: UserMenu,
  tags: ["approved"],
  parameters: { vizier: { id: "D5", replaces: null } },
  args: { name: "ganesha", role: "superadmin", onSignOut: () => {}, onOpenProfile: () => {} },
  decorators: [(Story) => <div className="w-212 bg-sidebar">{Story()}</div>],
} satisfies Meta<typeof UserMenu>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** The rail's avatar. Pressing it opens who is signed in and Sign out, to its right. */
export const Collapsed: Story = { args: { collapsed: true }, decorators: [(Story) => <div className="w-64 px-10">{Story()}</div>] };

/** In the desktop app nobody signs out: the menu only says who it is. */
export const CollapsedWithoutSignOut: Story = {
  args: { collapsed: true, onSignOut: undefined },
  decorators: [(Story) => <div className="w-64 px-10">{Story()}</div>],
};

const accounts = (over: Partial<UserMenuAccounts> = {}): UserMenuAccounts => ({
  active: "team",
  list: [
    { id: "local", kind: "local", label: "This computer" },
    { id: "team", kind: "server", label: "team", sub: "sam@team.example.com" },
    { id: "home", kind: "server", label: "home", sub: "sam@home.lan:8080" },
  ],
  onSwitch: () => {},
  onAdd: () => {},
  onManage: () => {},
  ...over,
});

const rail = [(Story: () => React.ReactNode) => <div className="flex h-480 w-64 items-end bg-shell px-10 pb-16">{Story()}</div>];

/** The desktop app: the avatar badged with the active server, and the menu that switches accounts. */
export const WithAccounts: Story = {
  args: { collapsed: true, name: "sam", role: "member", accounts: accounts(), signOutLabel: "Sign out of team" },
  decorators: rail,
};

/** This computer only: no badge, and nothing to sign out of. */
export const ThisComputerOnly: Story = {
  args: { collapsed: true, onSignOut: undefined, accounts: accounts({ active: "local", list: [{ id: "local", kind: "local", label: "This computer" }] }) },
  decorators: rail,
};

/** The menu's account list open, with a signed-out and an unreachable account. */
export const AccountProblems: Story = {
  render: () => (
    <Menu aria-label="Accounts" className="w-280">
      <AccountsMenuSection
        accounts={accounts({
          list: [
            { id: "local", kind: "local", label: "This computer" },
            { id: "team", kind: "server", label: "team", sub: "sam@team.example.com" },
            { id: "home", kind: "server", label: "home", sub: "sam@home.lan:8080", problem: "unreachable" },
            { id: "work", kind: "server", label: "work", sub: "s.ito@vizier.work.example", problem: "signed_out" },
          ],
        })}
      />
    </Menu>
  ),
};

/** Someone who only uses servers: a dashed Set up This computer instead of its row. */
export const NeverSetUpLocally: Story = {
  render: () => (
    <Menu aria-label="Accounts" className="w-280">
      <AccountsMenuSection accounts={accounts({ list: accounts().list.slice(1), onSetUpLocal: () => {} })} />
    </Menu>
  ),
};

/** The phone drawer: the same list with taller rows. */
export const PhoneSheet: Story = {
  render: () => (
    <div role="menu" aria-label="Accounts" className="flex w-360 flex-col rounded-t-xl bg-ground p-8">
      <AccountsMenuSection accounts={accounts()} roomy />
    </div>
  ),
};

export const States: Story = {
  tags: ["!autodocs"],
  parameters: statePseudo,
  render: (args) => (
    <StateGrid
      rows={[
        {
          cells: [
            { label: "Default", node: <div className="w-212"><UserMenu {...args} /></div> },
            { label: "Hover", pseudo: "hover", node: <div className="w-212"><UserMenu {...args} /></div> },
          ],
        },
      ]}
    />
  ),
};
