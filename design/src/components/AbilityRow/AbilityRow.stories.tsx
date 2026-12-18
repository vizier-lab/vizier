import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, userEvent, within } from "storybook/test";
import { AbilityList, AbilityRow, AbilitySubChoices, selfManageSummary, type SelfManageFamily } from "./AbilityRow";

const meta = {
  title: "Components/Actions & inputs/AbilityRow",
  component: AbilityRow,
  parameters: {
    vizier: { id: "X100", replaces: null },
    docs: {
      description: {
        component:
          "One thing an agent can do, in plain words: a tick, a note once it is on (a download, that it uses tokens, a warning), and its settings behind a short summary. Guided, Custom and Config use the same rows. `AbilitySubChoices` holds self-management's three kinds; unticking the last turns the row off (the page decides that).",
      },
    },
  },
  args: { label: "Listen and speak", checked: false, onChange: () => {} },
} satisfies Meta<typeof AbilityRow>;

export default meta;
type Story = StoryObj<typeof meta>;

/** What it can do, as Config shows it: summaries open the settings behind them. */
export const Playground: Story = {
  render: function Render() {
    const [on, setOn] = useState({ speech: true, draw: false, reflect: true, dream: true, self: false });
    const [open, setOpen] = useState<string | null>(null);
    const [self, setSelf] = useState<Record<SelfManageFamily, boolean>>({ addon: false, channel: false, mcp: false });
    const tick = (k: keyof typeof on) => (v: boolean) => setOn((o) => ({ ...o, [k]: v }));
    return (
      <div className="max-w-640">
        <AbilityList label="What it can do">
          <AbilityRow label="Listen and speak" checked={on.speech} onChange={tick("speech")} note="Downloads Whisper small (466 MB) and Kokoro (327 MB) the first time." summary="Whisper · Kokoro" expanded={open === "speech"} onExpandedChange={(e) => setOpen(e ? "speech" : null)}>
            <p className="type-small text-muted">The listening and speaking providers, models and voice.</p>
          </AbilityRow>
          <AbilityRow label="Draw pictures" checked={on.draw} onChange={tick("draw")} note="Uses tokens with the provider that draws." summary="OpenAI · dall-e-3" expanded={open === "draw"} onExpandedChange={(e) => setOpen(e ? "draw" : null)}>
            <p className="type-small text-muted">Who draws, and with which model.</p>
          </AbilityRow>
          <AbilityRow label="Learn from each chat" checked={on.reflect} onChange={tick("reflect")} note="A few minutes after a chat goes quiet, it saves what it learned to its memory. It uses tokens." />
          <AbilityRow label="Tidy its memory in dreams" checked={on.dream} onChange={tick("dream")} summary="Every night at 03:00" expanded={open === "dream"} onExpandedChange={(e) => setOpen(e ? "dream" : null)}>
            <p className="type-small text-muted">When it reviews what it learned, and with which model.</p>
          </AbilityRow>
          <AbilityRow
            label="Change its own connections"
            checked={on.self}
            onChange={(v) => {
              setOn((o) => ({ ...o, self: v }));
              setSelf({ addon: v, channel: v, mcp: v });
            }}
            summary={selfManageSummary(self)}
            expanded={open === "self"}
            onExpandedChange={(e) => setOpen(e ? "self" : null)}
          >
            <AbilitySubChoices
              value={self}
              onChange={(family, v) => {
                const next = { ...self, [family]: v };
                setSelf(next);
                if (!next.addon && !next.channel && !next.mcp) setOn((o) => ({ ...o, self: false }));
              }}
            />
          </AbilityRow>
        </AbilityList>
      </div>
    );
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const self = canvas.getByRole("checkbox", { name: "Change its own connections" });
    await userEvent.click(self);
    await userEvent.click(canvas.getByRole("button", { name: "Change its own connections: settings" }));
    for (const name of ["Addons", "Channels", "MCP servers"]) await userEvent.click(canvas.getByRole("checkbox", { name }));
    expect(self).toHaveAttribute("aria-checked", "false");
  },
};

/** Guided's rows: no summaries, the note under the name. */
export const Guided: Story = {
  render: () => (
    <AbilityList label="What can it do?" className="max-w-560">
      <AbilityRow label="Read the web" checked onChange={() => {}} />
      <AbilityRow label="Work with documents" checked onChange={() => {}} />
      <AbilityRow label="Run commands" checked onChange={() => {}} note="It gets full access to the machine Vizier runs on." />
      <AbilityRow label="Look after your other agents" checked={false} onChange={() => {}} />
    </AbilityList>
  ),
};

/** Someone who may see Config but not change what the agent manages. */
export const ReadOnly: Story = {
  render: () => (
    <AbilityList label="What it can do" className="max-w-560">
      <AbilityRow label="Change its own connections" checked readOnly onChange={() => {}} summary="Addons, Channels" />
    </AbilityList>
  ),
};
