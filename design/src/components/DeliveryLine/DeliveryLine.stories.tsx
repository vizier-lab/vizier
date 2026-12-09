import type { Meta, StoryObj } from "@storybook/react-vite";
import { Icon } from "../../icons/Icon";
import { TrailItem } from "../ActivityTrail/ActivityTrail";
import { Notice } from "../Notice/Notice";
import { TrailCall } from "../TrailCall/TrailCall";
import { DeliveryLine } from "./DeliveryLine";

const meta = {
  title: "Components/Chat/DeliveryLine",
  component: DeliveryLine,
  parameters: { vizier: { id: "059-B", replaces: null } },
  args: {
    subject: "Background work",
    words: "finished · run the test suite",
    tools: <Icon name="code" size={13} />,
    time: "3:20",
    children: (
      <TrailItem>
        <Notice compact>The script's code, calls and result open here.</Notice>
      </TrailItem>
    ),
  },
  decorators: [(Story) => <div className="w-720">{Story()}</div>],
} satisfies Meta<typeof DeliveryLine>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

export const Failed: Story = {
  args: { words: "failed · fetch the changelog", failed: true, time: "0:12" },
};

/** A subagent's or consultation's line opens its conversation. */
export const Worker: Story = {
  args: {
    subject: "researcher",
    words: "is asking · check the price sheet",
    tools: <Icon name="consult" size={13} />,
    time: undefined,
    children: undefined,
    onOpen: () => {},
  },
};

/** Several that arrived together fold into one line. */
export const Several: Story = {
  args: {
    subject: "3 results",
    words: "came back · 1 failed",
    tools: (
      <>
        <Icon name="code" size={13} />
        <Icon name="agent" size={13} />
      </>
    ),
    time: undefined,
    children: (
      <>
        <TrailCall label="Background work finished · run the test suite" icon={<Icon name="code" size={13} />} duration="3:20">
          <Notice compact>The script's record.</Notice>
        </TrailCall>
        <TrailCall label="Background work failed · fetch the changelog" icon={<Icon name="code" size={13} />} state="failed" duration="0:12">
          <Notice compact tone="failed">HTTP 403</Notice>
        </TrailCall>
        <TrailCall label="Subagent answered · compare the retry settings" icon={<Icon name="agent" size={13} />} onOpen={() => {}} />
      </>
    ),
  },
};
