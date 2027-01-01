import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { Button } from "../Button/Button";
import { IconButton } from "../IconButton/IconButton";
import { PageHeader } from "../PageHeader/PageHeader";
import { PageBar } from "./PageBar";

/** The top of every page: a plain title, and the buttons in a box that floats over what scrolls. */
const meta = {
  title: "Layout/PageBar",
  component: PageBar,
  tags: ["autodocs", "needs-review"],
  parameters: { vizier: { id: "X115", replaces: "webui/app/screens/shared/PageFrame.tsx" }, layout: "fullscreen" },
  args: { children: null },
} satisfies Meta<typeof PageBar>;
export default meta;
type Story = StoryObj<typeof meta>;

const actions = (
  <>
    <Button variant="primary" icon="plus">
      Add server
    </Button>
    <IconButton icon="bell" variant="ghost" aria-label="Notifications" />
  </>
);

export const Page: Story = {
  render: () => (
    <div className="h-200 bg-panel">
      <PageBar actions={actions}>
        <PageHeader size="bar" title="MCP servers" />
      </PageBar>
    </div>
  ),
};

/** A title too long for the page is cut, and its buttons stay. */
export const LongTitle: Story = {
  render: () => (
    <div className="h-200 bg-panel">
      <PageBar actions={actions}>
        <PageHeader size="bar" title="Every weekday morning, gather the open support tickets and summarise the ones nobody has answered yet" meta="version 4 · saved as version 5" />
      </PageBar>
    </div>
  ),
};

/** Beside an open panel there is little room, however wide the window: the buttons go under the title. */
export const LittleRoom: Story = {
  render: () => (
    <div className="@container h-200 w-400 bg-panel">
      <PageBar wrap actions={actions}>
        <PageHeader size="bar" title="Survive dropped clients" />
      </PageBar>
    </div>
  ),
};

/** Only the bell: no box, so it stays quiet. */
export const OneButton: Story = {
  render: () => (
    <div className="h-200 bg-panel">
      <PageBar actions={<IconButton icon="bell" variant="ghost" aria-label="Notifications" />}>
        <PageHeader size="bar" title="Dreams" />
      </PageBar>
    </div>
  ),
};

function Scrolling() {
  const [scrolled, setScrolled] = useState(false);
  return (
    <div className="relative h-320 bg-panel">
      <div className="absolute inset-x-0 top-0 z-20">
        <PageBar actions={actions}>
          <PageHeader size="bar" title="Runs" meta="webui · topic 21 of 21" />
        </PageBar>
      </div>
      <div
        className="h-full overflow-y-auto px-32 melt-under"
        data-melting={scrolled || undefined}
        tabIndex={0}
        aria-label="Runs"
        onScroll={(e) => setScrolled(e.currentTarget.scrollTop > 0)}
      >
        <div className="h-56" />
        <div className="h-200 rounded-lg bg-ink" />
        {Array.from({ length: 20 }, (_, i) => (
          <p key={i} className="py-10 type-ui text-fg">
            Run {20 - i}
          </p>
        ))}
      </div>
    </div>
  );
}

/** Nothing marks the header: what scrolls under it goes out just below the title. */
export const ContentUnderIt: Story = { render: () => <Scrolling /> };
