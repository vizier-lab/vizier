import type { Meta, StoryObj } from "@storybook/react-vite";
import { Button } from "../Button/Button";
import { UnsavedIndicator } from "../UnsavedIndicator/UnsavedIndicator";
import { ActionBar } from "./ActionBar";

const meta = {
  title: "Components/Layout/ActionBar",
  component: ActionBar,
  tags: ["approved"],
  parameters: { vizier: { id: "X4", replaces: null }, layout: "fullscreen" },
  args: {
    position: "bottom",
    start: <Button icon="chevron-left">Back</Button>,
    end: <Button variant="primary" trailingIcon="chevron-right">Continue to review</Button>,
  },
} satisfies Meta<typeof ActionBar>;

export default meta;
type Story = StoryObj<typeof meta>;

/** The New agent wizard's footer. */
export const Bottom: Story = {};

/** A form scrolling under its actions, which have nothing to say beside them. */
export const OverAForm: Story = {
  args: {
    start: undefined,
    end: (
      <>
        <Button>Cancel</Button>
        <Button variant="primary" icon="plus">
          Create agent
        </Button>
      </>
    ),
  },
  render: (args) => (
    <div className="h-320 overflow-y-auto bg-panel px-24" tabIndex={0} aria-label="New agent">
      {Array.from({ length: 12 }, (_, i) => (
        <p key={i} className="border-b border-border py-12 type-ui text-fg">
          Setting {i + 1}
        </p>
      ))}
      <ActionBar {...args} />
    </div>
  ),
};

/** The skill editor's top bar. */
export const Top: Story = {
  args: {
    position: "top",
    start: <span className="type-code text-muted">skills / <span className="text-fg">code-review</span></span>,
    end: (
      <>
        <UnsavedIndicator>Unsaved · draft kept in this browser</UnsavedIndicator>
        <Button>Discard</Button>
        <Button variant="primary" shortcut="Ctrl S">Save</Button>
      </>
    ),
  },
};
