import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, fireEvent, userEvent, waitFor, within } from "storybook/test";
import { FileTree } from "../FileTree/FileTree";
import { MenuDivider } from "../Menu/Menu";
import { MenuItem } from "../MenuItem/MenuItem";
import { ContextMenu } from "./ContextMenu";

const items = (
  <>
    <MenuItem icon="file-text" label="Open" />
    <MenuItem icon="globe" label="Open in Browser tab" />
    <MenuItem icon="external" label="Open in system browser" />
    <MenuDivider />
    <MenuItem icon="copy" label="Copy path" />
    <MenuItem icon="folder-open" label="Show in Finder" />
  </>
);

const meta = {
  title: "Components/Actions & inputs/ContextMenu",
  component: ContextMenu,
  parameters: { vizier: { id: "D96", replaces: null } },
  args: { at: { x: 48, y: 48 }, label: "index.html", onClose: () => {}, children: items },
  decorators: [(Story) => <div className="h-280 w-320">{Story()}</div>],
} satisfies Meta<typeof ContextMenu>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** From a row of the file tree, with the pointer or Shift+F10. */
export const OnATree: Story = {
  render: function Render(args) {
    const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
    return (
      <>
        <FileTree label="Files" nodes={[{ id: "index.html", kind: "file", label: "index.html", mono: true }]} expanded={new Set()} onToggle={() => {}} onSelect={() => {}} onMenu={(_, at) => setMenu(at)} />
        {menu && <ContextMenu {...args} at={menu} onClose={() => setMenu(null)} />}
      </>
    );
  },
  play: async ({ canvasElement }) => {
    const row = within(canvasElement).getByRole("treeitem");
    const page = within(canvasElement.ownerDocument.body);
    fireEvent.contextMenu(row, { clientX: 60, clientY: 30 });
    await waitFor(() => expect(page.getByRole("menuitem", { name: "Open" })).toHaveFocus());
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(page.queryByRole("menu")).toBeNull());
    await expect(row).toHaveFocus();
    await userEvent.keyboard("{Shift>}{F10}{/Shift}");
    await waitFor(() => expect(page.getByRole("menu", { name: "index.html" })).toBeVisible());
  },
};
