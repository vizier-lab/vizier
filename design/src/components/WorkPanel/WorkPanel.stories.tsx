import type { Meta, StoryObj } from "@storybook/react-vite";
import { WorkAsked, WorkFace, WorkRow } from "../WorkRow/WorkRow";
import { WorkPanel } from "./WorkPanel";

const noop = () => {};

const meta = {
  title: "Components/Chat/WorkPanel",
  component: WorkPanel,
  tags: ["approved"],
  parameters: { vizier: { id: "D62", replaces: "webui/app/components/BackgroundJobTray.tsx" } },
  args: { title: "Running in the background", onClose: noop, children: null },
  // The composer is its frame.
  decorators: [(Story) => <div className="w-720 max-w-full rounded-xl surface-lifted shadow-lift">{Story()}</div>],
} satisfies Meta<typeof WorkPanel>;

export default meta;
type Story = StoryObj<typeof meta>;

export const List: Story = {
  args: {
    meta: "3",
    children: (
      <>
        <WorkRow still face={<WorkFace>1</WorkFace>} words="Read the gateway logs" status="waiting for talos" time="1:12" onClick={noop} />
        <WorkRow live face={<WorkFace>2</WorkFace>} words="Compare the retry settings" time="1:12" onClick={noop} />
        <WorkRow still words="Count failed requests per hour" status="not delivered yet" time="2:04" onClick={noop} />
      </>
    ),
  },
};

export const Item: Story = {
  args: {
    title: "Read the gateway logs",
    face: <WorkFace>1</WorkFace>,
    meta: "1:12",
    onBack: noop,
    children: (
      <div className="flex flex-col gap-10">
        <WorkAsked>Read the gateway logs for the storm window and say where it started.</WorkAsked>
        <p className="type-ui text-fg">Which region should I read? There are logs for eu-west and us-east.</p>
        <p className="type-small text-faint">Waiting for talos to answer</p>
      </div>
    ),
  },
};
