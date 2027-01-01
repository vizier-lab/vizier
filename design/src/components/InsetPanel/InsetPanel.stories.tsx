import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, userEvent, within } from "storybook/test";
import { Button } from "../Button/Button";
import { FilterTabs } from "../FilterTabs/FilterTabs";
import { PageBar } from "../PageBar/PageBar";
import { PageHeader } from "../PageHeader/PageHeader";
import { ShellFrame } from "../Shell/ShellFrame";
import { InsetPanel } from "./InsetPanel";

const meta = {
  title: "Components/Shell/InsetPanel",
  component: InsetPanel,
  tags: ["needs-review"],
  parameters: {
    vizier: { id: "X117", replaces: null },
    layout: "fullscreen",
    docs: {
      description: {
        component:
          "What a page shows beside itself on a wide screen, in an inset of its own: the page narrows, stays in use, and nothing is dimmed. With too little room for both, it takes the page's place until it is closed. A phone uses SlideOver.",
      },
    },
  },
  args: { title: "Recent changes", onClose: () => {}, children: null },
} satisfies Meta<typeof InsetPanel>;

export default meta;
type Story = StoryObj<typeof meta>;

const CHANGES = ["Oz replaced GITHUB_TOKEN", "Ada saved SENTRY_DSN", "Oz deleted OLD_DEPLOY_KEY"];

function Demo({ footer }: { footer?: boolean }) {
  const [open, setOpen] = useState(true);
  const [width, setWidth] = useState(380);
  return (
    <ShellFrame
      rail={<div className="w-12" />}
      side={
        open
          ? {
              label: "Recent changes",
              width,
              onWidthChange: setWidth,
              content: (
                <InsetPanel title="Recent changes" onClose={() => setOpen(false)} footer={footer && <Button>Load more</Button>}>
                  {CHANGES.map((c) => (
                    <p key={c} className="border-b border-border pb-12 type-ui text-fg">
                      {c}
                    </p>
                  ))}
                </InsetPanel>
              ),
            }
          : undefined
      }
    >
      <PageBar actions={<Button onClick={() => setOpen(true)}>Recent changes</Button>}>
        <PageHeader size="bar" title="Secrets" />
      </PageBar>
    </ShellFrame>
  );
}

export const BesideAPage: Story = {
  render: () => <Demo />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await userEvent.click(canvas.getByRole("button", { name: "Close" }));
    await expect(canvas.queryByRole("complementary")).toBeNull();
    await userEvent.click(canvas.getByRole("button", { name: "Recent changes" }));
    await expect(canvas.getByRole("complementary", { name: "Recent changes" })).toBeVisible();
  },
};

export const WithAFooter: Story = { render: () => <Demo footer /> };

const TABS = [
  { value: "spec", label: "Spec" },
  { value: "files", label: "Files" },
  { value: "terminal", label: "Terminal" },
];

function Tabbed() {
  const [tab, setTab] = useState("files");
  return (
    <div className="h-400 w-380">
      <InsetPanel title="Project" onClose={() => {}} bar={<FilterTabs aria-label="Project panel" options={TABS} value={tab} onChange={setTab} />}>
        <p className="type-ui text-muted">What the tab holds.</p>
      </InsetPanel>
    </div>
  );
}

/** A panel that holds several things has its tabs in the title's place. */
export const WithTabs: Story = { render: () => <Tabbed /> };
