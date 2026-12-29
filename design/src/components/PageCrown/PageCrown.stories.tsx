import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState, type ReactNode } from "react";
import { SigilProfilesProvider } from "../../lib/SigilProfiles";
import { IconButton } from "../IconButton/IconButton";
import { PageBar } from "../PageBar/PageBar";
import { PageHeader } from "../PageHeader/PageHeader";
import { PageCrown } from "./PageCrown";

/** The top of a page: quiet dots, and the agent's color in its own conversation. */
const meta = {
  title: "Layout/PageCrown",
  component: PageCrown,
  tags: ["autodocs", "needs-review"],
  parameters: { vizier: { id: "X145", replaces: null }, layout: "fullscreen" },
  decorators: [
    (Story) => (
      <div className="relative isolate h-240 bg-panel">
        <Story />
        <div className="absolute inset-x-0 top-0">
          <PageBar actions={<IconButton icon="bell" variant="ghost" aria-label="Notifications" />}>
            <PageHeader size="bar" title="A night walk" />
          </PageBar>
        </div>
      </div>
    ),
  ],
} satisfies Meta<typeof PageCrown>;
export default meta;
type Story = StoryObj<typeof meta>;

export const Page: Story = {};

const inColor = (Story: () => ReactNode) => (
  <SigilProfilesProvider profiles={{ archivist: { color: "blue" } }}>
    <Story />
  </SigilProfilesProvider>
);

function Messages() {
  const [scrolled, setScrolled] = useState(false);
  return (
    <div
      tabIndex={0}
      aria-label="Conversation"
      data-melting={scrolled || undefined}
      onScroll={(e) => setScrolled(e.currentTarget.scrollTop > 0)}
      className="absolute inset-0 flex flex-col gap-16 overflow-y-auto px-32 pb-24 melt-under"
    >
      <span className="h-48 shrink-0" />
      {Array.from({ length: 12 }, (_, n) => (
        <p key={n} className="type-prose text-fg">
          The lamps along the river come on one by one, and the last ferry leaves without anybody on it.
        </p>
      ))}
    </div>
  );
}

/** Scroll it: the words go out below the title, over the agent's color. */
export const Conversation: Story = {
  args: { agentId: "archivist" },
  decorators: [inColor],
  render: (args) => (
    <>
      <PageCrown {...args} />
      <Messages />
    </>
  ),
};

/** Over a background the person chose there is neither. */
export const OverABackground: Story = {
  args: { agentId: "archivist" },
  decorators: [
    inColor,
    (Story) => (
      <div data-backdrop="chat">
        <Story />
      </div>
    ),
  ],
};
