import type { Meta, StoryObj } from "@storybook/react-vite";
import { UserMessage } from "../UserMessage/UserMessage";
import { QuoteButton, ReferenceChip, ReferenceLine } from "./Reference";

const QUOTE = "switch reads over only once the row counts match";

const meta = {
  title: "Components/Chat/Reference",
  component: ReferenceChip,
  parameters: { vizier: { id: "D76", replaces: null } },
  args: { kind: "quote", label: QUOTE, onRemove: () => {} },
  argTypes: { kind: { control: "inline-radio", options: ["quote", "file"] } },
} satisfies Meta<typeof ReferenceChip>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Words from a reply, in the message box. A long quote is cut to one line. */
export const Quote: Story = {};

export const File: Story = { args: { kind: "file", label: "counts.csv" } };

/** Offered beside selected text. */
export const Selection: Story = { render: () => <QuoteButton /> };

/** In the message once it is sent: pressing one shows where it came from. */
export const Sent: Story = {
  render: () => (
    <div className="w-560">
      <UserMessage
        seed="ganesha"
        time="09:14"
        references={
          <>
            <ReferenceLine kind="quote" label={QUOTE} onOpen={() => {}} />
            <ReferenceLine kind="file" label="counts.csv" onOpen={() => {}} />
          </>
        }
      >
        What if they never match?
      </UserMessage>
    </div>
  ),
};
