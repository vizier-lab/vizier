import type { Meta, StoryObj } from "@storybook/react-vite";
import { Avatar } from "../Avatar/Avatar";
import { AccountBadge, AccountMark, AccountProblemTag, AccountRow } from "./AccountMark";

const meta = {
  title: "Components/Data display/AccountMark",
  component: AccountMark,
  parameters: {
    vizier: { id: "X128", replaces: null },
    docs: { description: { component: "Which place an account is, in the desktop app's account menu and Settings › Desktop: a computer for This computer, the server's initial otherwise." } },
  },
  args: { kind: "server", label: "team" },
} satisfies Meta<typeof AccountMark>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Server: Story = {};

export const ThisComputer: Story = { args: { kind: "local", label: "This computer" } };

/** 28px, as in the Settings › Desktop rows. */
export const Small: Story = {
  render: () => (
    <div className="flex gap-8">
      <AccountMark kind="local" label="This computer" size={28} />
      <AccountMark kind="server" label="home.lan" size={28} />
    </div>
  ),
};

/** The rail avatar while a server account is active, collapsed rail and full row. */
export const AvatarBadge: Story = {
  render: () => (
    <div className="flex items-center gap-24 bg-shell p-16">
      <span className="relative flex">
        <Avatar name="sam" size="sm" square />
        <AccountBadge label="team" />
      </span>
    </div>
  ),
};

export const Rows: Story = {
  render: () => (
    <div role="menu" aria-label="Accounts" className="flex w-280 flex-col rounded-lg border border-border-strong surface-float p-6">
      <AccountRow kind="local" label="This computer" sub="Runs on this machine" active />
      <AccountRow kind="server" label="team" sub="sam@team.example.com" monoSub />
      <AccountRow kind="server" label="home" sub="sam@home.lan:8080" monoSub problem="unreachable" />
      <AccountRow kind="server" label="work" sub="s.ito@vizier.work.example" monoSub problem="signed_out" />
      <AccountRow kind="local" label="Set up This computer" sub="Run Vizier on this machine too" dashed />
    </div>
  ),
};

export const Problems: Story = {
  render: () => (
    <div className="flex flex-col gap-8">
      <AccountProblemTag problem="signed_out" />
      <AccountProblemTag problem="unreachable" />
      <AccountProblemTag problem="incompatible" />
      <AccountProblemTag problem="certificate_changed" />
      <AccountProblemTag problem="unavailable" />
    </div>
  ),
};
