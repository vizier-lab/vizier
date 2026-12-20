import type { Meta, StoryObj } from "@storybook/react-vite";
import { StateGrid, statePseudo } from "../../stories/StateGrid";
import { UserMenu } from "./UserMenu";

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
