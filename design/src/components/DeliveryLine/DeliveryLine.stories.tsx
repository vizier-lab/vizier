import type { Meta, StoryObj } from "@storybook/react-vite";
import { Icon } from "../../icons/Icon";
import { TrailItem } from "../ActivityTrail/ActivityTrail";
import { Notice } from "../Notice/Notice";
import { TextLink } from "../TextLink/TextLink";
import { TrailCall } from "../TrailCall/TrailCall";
import { DeliveryLine } from "./DeliveryLine";

const meta = {
  title: "Components/Chat/DeliveryLine",
  component: DeliveryLine,
  parameters: { vizier: { id: "059-B", replaces: null } },
  args: {
    subject: "Background work",
    words: "finished",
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
  args: { words: "failed", failed: true, time: "0:12" },
};

/** A subagent's or consultation's line unfolds its task and what it said, with a way into the whole conversation. */
export const Worker: Story = {
  args: {
    subject: "researcher",
    words: "is asking",
    tools: <Icon name="consult" size={13} />,
    time: undefined,
    children: (
      <TrailItem className="flex flex-col items-start gap-6">
        <p className="type-small text-faint">Check the price sheet</p>
        <p className="type-body-para text-muted">Which region's prices do you want, eu-west or us-east?</p>
        <TextLink>Open conversation</TextLink>
      </TrailItem>
    ),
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
        <TrailCall label="Subagent answered · compare the retry settings" icon={<Icon name="agent" size={13} />}>
          <p className="type-small text-faint">Compare the retry settings</p>
        </TrailCall>
      </>
    ),
  },
};
