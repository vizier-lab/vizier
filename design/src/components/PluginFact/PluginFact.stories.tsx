import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, within } from "storybook/test";
import { CodeBlock } from "../CodeBlock/CodeBlock";
import { Notice } from "../Notice/Notice";
import { PluginHead } from "../PluginHead/PluginHead";
import { SettingsSection } from "../SettingsSection/SettingsSection";
import { PluginFact, PluginFacts } from "./PluginFact";

const meta = {
  title: "Components/Plugins/PluginFact",
  component: PluginFact,
  tags: ["needs-review"],
  parameters: { vizier: { id: "X142" } },
  args: { icon: "eye", name: "Read every message, tool call and reply", detail: "Of the agents that have it" },
  decorators: [(Story) => <div className="w-640 max-w-full">{Story()}</div>],
  render: (args) => (
    <PluginFacts>
      <PluginFact {...args} />
    </PluginFacts>
  ),
} satisfies Meta<typeof PluginFact>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** What it needs on the server, before approval: presence only. */
export const Requirements: Story = {
  render: () => (
    <PluginFacts aria-label="What it needs">
      <PluginFact state="met" name="Node.js 20 or newer" detail="To build and run. The version is checked once you approve" fact="Found" />
      <PluginFact state="missing" name="Git LFS" detail="To fetch its word lists" fact="Missing" tone="failed" command="sudo apt install git-lfs" />
      <PluginFact state="unknown" name="Tesseract" detail="Optional. Without it, text in pictures isn’t checked" fact="Missing" command="sudo apt install tesseract-ocr" />
    </PluginFacts>
  ),
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getAllByRole("listitem")).toHaveLength(3);
  },
};

/** A whole review: what it may do first, then what runs, word for word. */
export const Review: Story = {
  render: () => (
    <div className="flex flex-col">
      <PluginHead name="Data Guard" version="1.4.0" summary="Stops customer data from leaving in messages, tool calls and replies." meta={["Harbour IT", "MIT"]} />
      <SettingsSection title="What it asks for">
        <PluginFacts>
          <PluginFact icon="eye" name="Read every message, tool call and reply" detail="Of the agents that have it" />
          <PluginFact icon="pencil" name="Change or block them" />
          <PluginFact icon="globe" name="Use the network" detail="It says: only harbour.example" />
        </PluginFacts>
        <Notice tone="retrying" icon="alert" title="It runs with everything Vizier can reach on this server.">
          The list above limits what it may ask of Vizier, not what its program can do. Install it only if you trust its author.
        </Notice>
      </SettingsSection>
      <SettingsSection title="What will run" description="To build it, with up to 10 minutes.">
        <CodeBlock language="command" code="sh ./install.sh" />
        <CodeBlock filename="install.sh" lineNumbers code={"#!/bin/sh\nset -e\nnpm ci\nnpm run build"} />
      </SettingsSection>
    </div>
  ),
};

export const ReviewPhone: Story = { ...Review, globals: { viewport: { value: "mobile1" } } };
