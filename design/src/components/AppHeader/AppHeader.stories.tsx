import type { Meta, StoryObj } from "@storybook/react-vite";
import { AppHeader } from "./AppHeader";
import { IconButton } from "../IconButton/IconButton";
import { TestingControl } from "../TestingControl/TestingControl";

const buttons = (
  <>
    <IconButton variant="ghost" icon="chat" aria-label="Show chat" />
    <IconButton variant="ghost" icon="more" aria-label="App menu" />
  </>
);

const meta = {
  title: "Components/Apps/AppHeader",
  component: AppHeader,
  parameters: { vizier: { id: "A1", replaces: null } },
  args: {
    name: "Habits",
    children: (
      <>
        <IconButton variant="ghost" icon="refresh" aria-label="Reload app" />
        {buttons}
      </>
    ),
  },
} satisfies Meta<typeof AppHeader>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

export const TestRun: Story = {
  args: {
    children: (
      <>
        <TestingControl label="Testing v5" onStop={() => {}} />
        {buttons}
      </>
    ),
  },
};
