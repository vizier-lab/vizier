import type { Meta, StoryObj } from "@storybook/react-vite";
import { UserMessage } from "../UserMessage/UserMessage";
import { QuoteButton, ReferenceChip, ReferenceLine } from "./Reference";

const QUOTE = "switch reads over only once the row counts match";

const meta = {
  title: "Components/Chat/Reference",
  component: ReferenceChip,
  parameters: { vizier: { id: "D76", replaces: null } },
  args: { kind: "quote", label: QUOTE, onRemove: () => {} },
  argTypes: { kind: { control: "inline-radio", options: ["quote", "file", "artifact", "page", "path", "folder", "run"] } },
} satisfies Meta<typeof ReferenceChip>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Words from a reply, in the message box. A long quote is cut to one line. */
export const Quote: Story = {};

export const File: Story = { args: { kind: "file", label: "counts.csv" } };

/** Lines quoted from a file of a project: where they are, then what they say. */
export const FromAFile: Story = { args: { kind: "artifact", source: "stream.rs:15-17", label: "Ok(()) => true," } };

/** The file changed since: the lines quoted are no longer there. */
export const Gone: Story = { args: { kind: "artifact", source: "stream.rs:15-17", label: "Ok(()) => true,", gone: true } };

/** What a message about a project can point at. */
export const FromAProject: Story = {
  render: () => (
    <div className="flex flex-wrap gap-6">
      <ReferenceChip kind="page" source="localhost:3000" label="Lost connection" onRemove={() => {}} />
      <ReferenceChip kind="path" label="crates/vizier-http/src/ws.rs" onRemove={() => {}} />
      <ReferenceChip kind="folder" label="crates/vizier-core/" onRemove={() => {}} />
      <ReferenceChip kind="run" label="cargo test" onRemove={() => {}} />
    </div>
  ),
};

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
