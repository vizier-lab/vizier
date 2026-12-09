import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { Composer } from "../Composer/Composer";
import { WorkAsked, WorkFace, WorkRow } from "../WorkRow/WorkRow";
import { StatusPanel } from "./StatusPanel";
import { StatusStrip, type StatusStripItem, type StatusStripItemId, type StatusStripProps } from "./StatusStrip";

const items: StatusStripItem[] = [
  { id: "work", icon: "briefcase", label: "Background work", count: 3, state: "running" },
  { id: "subagents", icon: "agent", label: "Subagents", count: 2, state: "asking" },
  { id: "consultations", icon: "consult", label: "Consultations", count: 1, state: "waiting" },
  { id: "files", icon: "attach", label: "Session files", count: 3 },
];

/** The pills over a composer, with a subagents list that opens one into its conversation. */
function Demo({ items: shown, sheet, start = null }: { items: StatusStripItem[]; sheet?: boolean; start?: StatusStripItemId | null }) {
  const [open, setOpen] = useState<StatusStripItemId | null>(start);
  const [item, setItem] = useState(false);
  const [value, setValue] = useState("");
  const close = () => {
    setOpen(null);
    setItem(false);
  };
  const back: StatusStripProps["onBack"] = item ? () => setItem(false) : undefined;
  return (
    <div className="flex h-480 w-720 max-w-full flex-col justify-end">
      <StatusStrip
        items={shown}
        open={open}
        onToggle={(id) => {
          setOpen(id);
          setItem(false);
        }}
        onClose={close}
        onBack={back}
        sheet={sheet}
        panel={
          open &&
          (open === "btw" ? (
            <StatusPanel title="/btw" meta="never saved" label="Side chat" onClose={close}>
              <p className="py-12 type-ui text-fg">The retry settings are read when the gateway starts.</p>
            </StatusPanel>
          ) : item ? (
            <StatusPanel title="Read the gateway logs" face={<WorkFace>1</WorkFace>} meta="1:12" onBack={back} onClose={close}>
              <div className="flex flex-col gap-10 py-4">
                <WorkAsked>Read the gateway logs for the storm window and say where it started.</WorkAsked>
                <p className="type-ui text-fg">Which region should I read? There are logs for eu-west and us-east.</p>
                <p className="type-small text-faint">Waiting for talos to answer</p>
              </div>
            </StatusPanel>
          ) : (
            <StatusPanel title="Subagents" meta="1 asking · 1 running" onClose={close}>
              <WorkRow still face={<WorkFace>1</WorkFace>} words="Read the gateway logs" status="waiting for talos" time="1:12" onClick={() => setItem(true)} />
              <WorkRow live face={<WorkFace>2</WorkFace>} words="Compare the retry settings" time="1:12" onClick={() => setItem(true)} />
            </StatusPanel>
          ))
        }
      />
      <Composer agentName="talos" value={value} onValueChange={setValue} onSend={() => setValue("")} lifted context={{ used: 21000, window: 200000 }} />
    </div>
  );
}

const meta = {
  title: "Components/Chat/StatusStrip",
  component: StatusStrip,
  tags: ["approved"],
  parameters: { vizier: { id: "D62", replaces: "webui/app/components/BackgroundJobTray.tsx" } },
  args: { items, open: null, onToggle: () => {}, onClose: () => {} },
} satisfies Meta<typeof StatusStrip>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = { render: () => <Demo items={items} /> };

export const Open: Story = { render: () => <Demo items={items} start="subagents" /> };

/** Nothing running and no files: no row at all. */
export const Idle: Story = { render: () => <Demo items={[]} /> };

export const FilesOnly: Story = { render: () => <Demo items={[items[3]]} /> };

export const Starting: Story = { render: () => <Demo items={[{ ...items[0], count: 1, state: "starting" }]} /> };

export const PhoneSheet: Story = { render: () => <Demo items={items} sheet start="subagents" /> };

/** A side question has a pill of its own until it is closed. */
export const SideChat: Story = {
  render: () => <Demo items={[items[1], { id: "btw", text: "/btw", label: "Side chat", state: "running" }]} />,
};
