import type { Meta, StoryObj } from "@storybook/react-vite";
import { MockupCard } from "./MockupCard";

const Page = () => (
  <span className="flex size-full flex-col justify-center gap-8 bg-raised p-12">
    <span className="type-small-medium text-fg">Appearance</span>
    <span className="flex gap-6">
      {["Light", "Dark", "System"].map((name) => (
        <span key={name} className="flex-1 rounded-sm border border-border-strong p-6 type-mono-xs text-muted">
          {name}
        </span>
      ))}
    </span>
  </span>
);

const meta = {
  title: "Components/Projects/MockupCard",
  component: MockupCard,
  parameters: { vizier: { id: "D90", replaces: null } },
  args: {
    name: "Theme picker",
    source: "mockups/us1-theme-picker.html",
    state: "waiting",
    preview: <Page />,
    onOpen: () => {},
    onOpenInBrowser: () => {},
    onApprove: () => {},
    onAskForChanges: () => {},
  },
  decorators: [(Story) => <div className="w-640 max-w-full">{Story()}</div>],
} satisfies Meta<typeof MockupCard>;

export default meta;
type Story = StoryObj<typeof meta>;

export const NeedsYou: Story = {};
export const Approved: Story = { args: { state: "approved", note: "Approved 31 Dec" } };
/** The agent has been told what to change. It can still be approved as it is. */
export const ChangesAskedFor: Story = { args: { state: "asked" } };
/** A design kept somewhere else: there is nothing to draw here. */
export const Link: Story = { args: { name: "Reading page", source: "figma.com/design/reading-page", preview: undefined, onOpenInBrowser: undefined } };
export const Missing: Story = { args: { state: "missing" } };
