import type { Meta, StoryObj } from "@storybook/react-vite";
import { TextField } from "../TextField/TextField";
import { SettingsFold } from "./SettingsFold";

const meta = {
  title: "Components/Layout/SettingsFold",
  component: SettingsFold,
  parameters: {
    vizier: { id: "X105", replaces: null },
    docs: { description: { component: "Rarely changed settings folded under one row inside a settings section: an agent's limits, its Advanced settings." } },
  },
  args: {
    label: "Limits and pictures",
    summary: "From the model",
    children: (
      <div className="grid grid-cols-2 gap-14">
        <TextField label="Context window" placeholder="From the model" />
        <TextField label="Longest reply" placeholder="From the model" />
      </div>
    ),
  },
  decorators: [(Story) => <div className="w-560 px-8">{Story()}</div>],
} satisfies Meta<typeof SettingsFold>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Folded: Story = {};
export const Open: Story = { args: { defaultOpen: true } };
export const NoSummary: Story = { args: { label: "Time limits, long chats, group chats, memory search", summary: undefined } };
