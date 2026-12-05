import type { Meta, StoryObj } from "@storybook/react-vite";
import { StateGrid, interactionCells, statePseudo } from "../../stories/StateGrid";
import { EmptyState } from "../EmptyState/EmptyState";
import { Switch } from "../Switch/Switch";
import { StatusStrip } from "./StatusStrip";
import { StatusPanel } from "./StatusPanel";

const items = [
  { id: "memory" as const, icon: "memory" as const, label: "recalled passages", count: 3 },
  { id: "work" as const, icon: "briefcase" as const, label: "background work running", count: 2, busy: true },
  { id: "subagents" as const, icon: "agent" as const, label: "subagents at work", count: 2, dot: "warn" as const },
  { id: "consultations" as const, icon: "consult" as const, label: "consultations open, one is asking", count: 2, dot: "warn" as const },
  { id: "files" as const, icon: "attach" as const, label: "session files", count: 4 },
];

const meta = {
  title: "Components/Chat/StatusStrip",
  component: StatusStrip,
  tags: ["approved"],
  parameters: { vizier: { id: "D62", replaces: "webui/app/components/BackgroundJobTray.tsx" } },
  args: { items },
} satisfies Meta<typeof StatusStrip>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** A chat that has done nothing yet: every section still shows, at zero. */
export const Idle: Story = { args: { items: items.map((i) => ({ ...i, count: 0, busy: false, dot: undefined })) } };

/**
 * The strip and its panel, as the chat draws them: click a count to open the panel,
 * and its x to close it again.
 */
export const Interactive: Story = {
  render: () => (
    <div className="flex h-600 items-end justify-center bg-panel p-24">
      <div className="flex w-1000 flex-col gap-8">
        <div className="h-84 rounded-xl border border-border bg-surface" />
        <StatusStrip items={items} panelGap={100}>
          {(item, close) => (
            <StatusPanel
              title={item.id === "memory" ? "Recalled memory" : item.id === "work" ? "Background work" : item.id === "subagents" ? "Subagents" : item.id === "consultations" ? "Consultations" : "Session files"}
              meta={item.count}
              onClose={close}
            >
              <ul className="flex flex-col">
                {["ops/on-call-rotation", "incidents/2026-10-db-failover"].map((p) => (
                  <li key={p} className="truncate px-8 py-6 type-mono-sm text-fg">
                    {p}
                  </li>
                ))}
              </ul>
            </StatusPanel>
          )}
        </StatusStrip>
      </div>
    </div>
  ),
};

/** The panel an item opens, hovering above the composer. */
export const WithPanel: Story = {
  render: () => (
    <div className="flex h-600 items-end justify-center bg-panel p-24">
      <div className="flex w-1000 flex-col gap-8">
        <div className="h-84 rounded-xl border border-border bg-surface" />
        <StatusStrip items={items} open="memory" panelGap={100}>
          {(item, close) => (
            <StatusPanel
              title={item.id === "memory" ? "Recalled memory" : item.id === "work" ? "Background work" : item.id === "subagents" ? "Subagents" : item.id === "consultations" ? "Consultations" : "Session files"}
              meta={item.id === "work" ? "2 running" : item.count}
              onClose={close}
              search={<div className="h-34 rounded-md border border-border-strong bg-surface" />}
              footer={<span className="type-small text-faint">Ranked by relevance</span>}
            >
              <ul className="flex flex-col">
                {["ops/on-call-rotation", "incidents/2026-10-db-failover", "people/mira"].map((p) => (
                  <li key={p} className="truncate px-8 py-6 type-mono-sm text-fg">
                    {p}
                  </li>
                ))}
              </ul>
            </StatusPanel>
          )}
        </StatusStrip>
      </div>
    </div>
  ),
};

/** The panel with nothing in it: the empty state keeps its margin from the border. */
export const EmptyPanel: Story = {
  render: () => (
    <div className="flex h-600 items-end justify-center bg-panel p-24">
      <div className="flex w-1000 flex-col gap-8">
        <div className="h-84 rounded-xl border border-border bg-surface" />
        <StatusStrip items={items} open="memory" panelGap={100}>
          {(_item, close) => (
            <StatusPanel
              title="Recalled memory"
              meta="0 passages"
              onClose={close}
              search={<div className="h-34 rounded-md border border-border-strong bg-surface" />}
            >
              <EmptyState
                kind="empty"
                icon="memory"
                title="Nothing recalled"
                message="Passages the agent reads from memory appear here."
              />
            </StatusPanel>
          )}
        </StatusStrip>
      </div>
    </div>
  ),
};

export const States: Story = {
  tags: ["!autodocs"],
  parameters: statePseudo,
  render: () => (
    <StateGrid rows={[{ cells: interactionCells(() => <StatusStrip items={items} />).filter((c) => c.label !== "Pressed") }]} />
  ),
};

const work = items[1];

/** Each dot: running (steady), starting (pulsing), needs attention, failed. Off reads `off` instead of a number. */
export const Dots: Story = {
  render: () => (
    <div className="flex flex-col gap-12">
      <StatusStrip items={[{ ...work, busy: false, dot: "live" as const }]} fullWidth={false} />
      <StatusStrip items={[{ ...work, busy: false, dot: "pulse" as const }]} fullWidth={false} />
      <StatusStrip items={[{ ...work, busy: false, dot: "warn" as const }]} fullWidth={false} />
      <StatusStrip items={[{ ...work, busy: false, dot: "fail" as const }]} fullWidth={false} />
      <StatusStrip items={[{ ...work, busy: false, display: "off", count: 0, label: "background work off" }]} fullWidth={false} />
    </div>
  ),
};

/** A panel with a control beside its title: a switch. */
export const PanelWithHeaderAction: Story = {
  render: () => (
    <div className="flex h-600 items-end justify-center bg-panel p-24">
      <div className="flex w-1000 flex-col gap-8">
        <div className="h-84 rounded-xl border border-border bg-surface" />
        <StatusStrip items={items} open="work" panelGap={100}>
          {(_item, close) => (
            <StatusPanel
              title="Background work"
              meta="2 running"
              onClose={close}
              headerAction={<Switch checked onCheckedChange={() => {}} aria-label="Background work" />}
            >
              <ul className="flex flex-col">
                {["Draft the incident follow-up  ·  0:42", "Re-index ops runbooks  ·  2:10"].map((p) => (
                  <li key={p} className="truncate px-8 py-6 type-mono-sm text-fg">
                    {p}
                  </li>
                ))}
              </ul>
            </StatusPanel>
          )}
        </StatusStrip>
      </div>
    </div>
  ),
};
