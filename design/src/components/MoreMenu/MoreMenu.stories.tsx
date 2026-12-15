import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, waitFor, within } from "storybook/test";
import { MenuDivider } from "../Menu/Menu";
import { MenuItem } from "../MenuItem/MenuItem";
import { MoreMenu } from "./MoreMenu";

const rename = fn();

const meta = {
  title: "Components/Actions & inputs/MoreMenu",
  component: MoreMenu,
  tags: ["needs-review"],
  parameters: {
    vizier: { id: "X110", replaces: null },
    docs: { description: { component: "The “…” beside a row, on a card or in a page's header. It closes on a choice, on Escape and on a press outside." } },
  },
  args: {
    label: "More for orders.csv",
    children: (
      <>
        <MenuItem label="Rename" onClick={rename} />
        <MenuItem label="Download" />
        <MenuDivider />
        <MenuItem label="Delete" tone="danger" />
      </>
    ),
  },
  decorators: [(Story) => <div className="flex h-200 w-252 justify-end">{Story()}</div>],
} satisfies Meta<typeof MoreMenu>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** Beside a small title. */
export const Small: Story = { args: { size: "sm" } };

export const Opens: Story = {
  play: async ({ canvasElement }) => {
    const button = within(canvasElement).getByRole("button", { name: "More for orders.csv" });
    const menu = within(document.body);
    rename.mockClear();

    await userEvent.click(button);
    await waitFor(() => expect(menu.getByRole("menuitem", { name: "Rename" })).toHaveFocus());
    await userEvent.keyboard("{Escape}");
    await expect(menu.queryByRole("menu")).toBeNull();
    await expect(button).toHaveFocus();

    await userEvent.click(button);
    await userEvent.click(canvasElement);
    await expect(menu.queryByRole("menu")).toBeNull();

    await userEvent.click(button);
    await userEvent.click(menu.getByRole("menuitem", { name: "Rename" }));
    await expect(rename).toHaveBeenCalledOnce();
    await expect(menu.queryByRole("menu")).toBeNull();

    // Left open, so the catalogue and the contrast check see it.
    await userEvent.click(button);
    await expect(menu.getByRole("menu")).toBeVisible();
  },
};
