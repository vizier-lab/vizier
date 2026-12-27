import type { Meta, StoryObj } from "@storybook/react-vite";
import { Skeleton } from "./Skeleton";

const meta = {
  title: "Components/Feedback/Skeleton",
  component: Skeleton,
  tags: ["approved"],
  parameters: { vizier: { id: "D31", replaces: "webui/app/components/Skeleton.tsx" } },
  args: { variant: "rows" },
  argTypes: { variant: { control: "select", options: ["block", "lines", "rows", "sections", "prose", "form", "chat"] } },
  decorators: [(Story) => <div className="w-768 max-w-full">{Story()}</div>],
} satisfies Meta<typeof Skeleton>;

export default meta;
type Story = StoryObj<typeof meta>;

/** An entry list. */
export const Rows: Story = {};

/** A page of named sections. */
export const Sections: Story = { args: { variant: "sections" } };

/** A skill, a memory document, a task. */
export const Prose: Story = { args: { variant: "prose" } };

export const Form: Story = { args: { variant: "form" } };

/** While a conversation's history loads. */
export const Chat: Story = { args: { variant: "chat" } };

/** Short text, in a dialog or a panel. */
export const Lines: Story = { args: { variant: "lines", lines: 5 } };

/** One box the size of a control, sized by its caller. */
export const Block: Story = { args: { variant: "block", className: "h-40" } };
