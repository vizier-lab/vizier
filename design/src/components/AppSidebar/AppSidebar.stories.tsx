import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, within } from "storybook/test";
import { AppSidebar, AppSidebarHeader } from "./AppSidebar";

const meta = {
  title: "Components/Apps/AppSidebar",
  component: AppSidebar,
  tags: ["approved"],
  parameters: { vizier: { id: "A4", replaces: null } },
  args: {
    "aria-label": "Expense tracker",
    className: "h-560! w-244 bg-shell",
    header: <AppSidebarHeader name="Expense tracker" subline="v4 · edited 2 hours ago" icon="wallet" open={false} onClick={() => {}} />,
    onEvent: fn(),
    description: {
      context: { id: "month", label: "Month", value: "12", options: [{ value: "12", label: "December" }, { value: "11", label: "November" }] },
      search: { placeholder: "Search expenses" },
      action: { id: "add", label: "Add expense" },
      rows: [
        { id: "overview", label: "Overview", icon: "chart-column" },
        { id: "recurring", label: "Recurring", icon: "refresh", due: 2 },
      ],
      groups: [{ id: "cats", label: "Categories", add: { id: "new-cat", label: "New category" }, rows: [{ id: "food", label: "Groceries", icon: "shopping-cart", fact: 412 }] }],
      filters: [{ id: "unpaid", label: "Only unpaid", type: "switch", value: false }],
      foot: [{ id: "budgets", label: "Budgets", icon: "sliders" }],
      status: "Last added 2 hours ago",
      current: "overview",
    },
  },
} satisfies Meta<typeof AppSidebar>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Full: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    await userEvent.click(canvas.getByRole("button", { name: /Groceries/ }));
    await expect(args.onEvent).toHaveBeenCalledWith({ type: "select", id: "food" });
    await userEvent.click(canvas.getByRole("button", { name: "New category" }));
    await expect(args.onEvent).toHaveBeenCalledWith({ type: "add", id: "new-cat" });
    await userEvent.click(canvas.getByRole("switch", { name: "Only unpaid" }));
    await expect(args.onEvent).toHaveBeenCalledWith({ type: "filter", id: "unpaid", value: true });
    await userEvent.type(canvas.getByRole("searchbox", { name: "Search expenses" }), "t");
    await expect(args.onEvent).toHaveBeenCalledWith({ type: "search", value: "t" });
  },
};

/** The page is still starting: the last sidebar, which can't be pressed. */
export const NotReady: Story = { args: { disabled: true } };

export const RowsOnly: Story = { args: { description: { rows: [{ id: "a", label: "Notes" }], current: "a" } } };
