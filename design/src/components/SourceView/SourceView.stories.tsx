import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import type { CodeLine } from "../CodeBlock/CodeBlock";
import { SourceView } from "./SourceView";

const TOKENS: CodeLine[] = [
  [{ text: "impl", tone: "keyword" }, { text: " StreamSink {" }],
  [{ text: "    " }, { text: "/// Sends to everyone still reading.", tone: "comment" }],
  [{ text: "    " }, { text: "pub fn", tone: "keyword" }, { text: " " }, { text: "emit", tone: "function" }, { text: "(&self, event: StreamEvent) {" }],
  [{ text: "        " }, { text: "let mut", tone: "keyword" }, { text: " subs = self.subscribers.lock();" }],
  [{ text: "        subs.retain(|tx| " }, { text: "match", tone: "keyword" }, { text: " tx.try_send(event.clone()) {" }],
  [{ text: "            Ok(()) => " }, { text: "true", tone: "keyword" }, { text: "," }],
  [{ text: "            Err(_) => " }, { text: "false", tone: "keyword" }, { text: "," }],
  [{ text: "        });" }],
  [{ text: "    }" }],
  [],
  [{ text: "}" }],
];
const CODE = TOKENS.map((line) => line.map((t) => t.text).join("")).join("\n");

const meta = {
  title: "Components/Projects/SourceView",
  component: SourceView,
  parameters: { vizier: { id: "D81", replaces: null } },
  args: { code: CODE, tokens: TOKENS, label: "stream.rs", marks: { 3: "mod", 5: "add", 6: "add", 7: "add", 11: "del" } },
  decorators: [(Story) => <div className="w-640 bg-panel">{Story()}</div>],
} satisfies Meta<typeof SourceView>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Green lines are new, amber ones changed, and a red notch says something was removed there. */
export const Default: Story = {};

/** The lines a quote came from. */
export const Highlighted: Story = { args: { highlight: [5, 7] } };

export const Plain: Story = { args: { tokens: undefined, marks: undefined } };

export const Editing: Story = {
  render: (args) => {
    const [code, setCode] = useState(args.code);
    return <SourceView {...args} tokens={undefined} marks={undefined} code={code} onChange={setCode} />;
  },
};
