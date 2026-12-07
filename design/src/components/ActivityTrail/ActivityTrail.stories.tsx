import type { Meta, StoryObj } from "@storybook/react-vite";
import { CallArguments } from "../CallArguments/CallArguments";
import { CallGlyphIcon, type CallIconItem } from "../CallIcons/CallIcons";
import { Fold } from "../Fold/Fold";
import { Notice } from "../Notice/Notice";
import { RunDetail } from "../RunDetail/RunDetail";
import { ScriptCall } from "../ScriptCall/ScriptCall";
import { Thought } from "../Thought/Thought";
import { TrailCall } from "../TrailCall/TrailCall";
import { ActivityTrail } from "./ActivityTrail";

const memory: CallIconItem = { key: "memory", label: "Memory", glyph: { icon: "memory" }, count: 3 };
const web: CallIconItem = { key: "web", label: "Web", glyph: { icon: "globe" }, count: 2 };
const notion: CallIconItem = { key: "mcp:notion", label: "Notion (MCP)", glyph: { brand: "notion" }, count: 1 };
const memIcon = <CallGlyphIcon glyph={memory.glyph} size={13} />;
const webIcon = <CallGlyphIcon glyph={web.glyph} size={13} />;

const meta = {
  title: "Components/Chat/ActivityTrail",
  component: ActivityTrail,
  tags: ["approved"],
  parameters: { vizier: { id: "D49", replaces: "webui/app/components/ActivityTrail.tsx" } },
  args: {
    state: "done",
    agentName: "Archivist",
    title: "worked",
    tools: (
      <>
        <CallGlyphIcon glyph={{ icon: "memory" }} size={13} />
        <CallGlyphIcon glyph={{ icon: "globe" }} size={13} />
        <CallGlyphIcon glyph={{ brand: "notion" }} size={13} />
      </>
    ),
    counts: "18.4s",
    defaultExpanded: true,
  },
  decorators: [(Story) => <div className="w-720">{Story()}</div>],
} satisfies Meta<typeof ActivityTrail>;

export default meta;
type Story = StoryObj<typeof meta>;

const CODE = 'hits = memory_search(query="vector db benchmark", limit=8)\nnotes = [memory_read(h["bundle"], h["path"]) for h in hits[:4]]\nnotion.create_page(title="Vector database benchmark, December", ...)';

/** Finished, opened: each step marked by what it used, then its time and a chevron. */
export const Done: Story = {
  render: (args) => (
    <ActivityTrail {...args}>
      <TrailCall label="Search infra for benchmark notes" icon={memIcon} duration="1.1s" />
      <Thought>Three notes, but the newest contradicts the other two on recall at 10k vectors. Reading it in full before I summarise anything.</Thought>
      <TrailCall label="Check the published numbers" icon={webIcon} duration="4.8s" />
      <TrailCall label="File the summary in Notion" icon={memIcon} more={1} duration="1.6s" defaultOpen>
        <RunDetail
          code={CODE}
          calls={
            <>
              <ScriptCall icon={memIcon} name="memory_search" args='"vector db benchmark"' more={1} duration="0.4s" />
              <ScriptCall icon={memIcon} name="memory_read" repeat={4} args="infra/qdrant.md" more={1} duration="0.3s" />
              <ScriptCall
                icon={<CallGlyphIcon glyph={notion.glyph} size={13} />}
                name="notion.create_page"
                args='"Vector database benchmark, December"'
                more={5}
                duration="0.9s"
                details={
                  <CallArguments
                    onCopy={() => {}}
                    value={{
                      parent: { database_id: "1f2c9a7e-55b0-4c1d-9d0e-2b7f6e3a8c11" },
                      title: "Vector database benchmark, December",
                      tags: ["infra", "benchmarks", "qdrant"],
                      children: [{ type: "heading_2" }, { type: "table" }, { type: "paragraph" }],
                      icon: null,
                      archived: false,
                    }}
                  />
                }
              />
            </>
          }
        />
      </TrailCall>
    </ActivityTrail>
  ),
};

/** Working: a spinner, the words shimmer, the tools used so far follow them (the newest live). */
export const Live: Story = {
  args: {
    state: "live",
    title: "Check the published numbers",
    tools: (
      <>
        {memIcon}
        <span className="text-live-text">{webIcon}</span>
      </>
    ),
  },
  render: (args) => (
    <ActivityTrail {...args}>
      <TrailCall label="Search infra for benchmark notes" icon={memIcon} duration="1.1s" />
      <Thought>The benchmark notes live in the infra bundle. Search there first rather than the whole memory.</Thought>
      <TrailCall label="Check the published numbers" icon={webIcon} state="running" />
    </ActivityTrail>
  ),
};

/** A call inside failed: marked where it happened, with its notice. */
export const CallFailed: Story = {
  args: { title: "worked", tools: memIcon, counts: "4.1s" },
  render: (args) => (
    <ActivityTrail {...args}>
      <TrailCall label="File the summary" icon={memIcon} duration="0.6s" state="failed" defaultOpen>
        <ScriptCall icon={memIcon} name="memory_search" args='"vector db benchmark"' duration="0.3s" />
        <ScriptCall icon={memIcon} name="memory_write" args="vector-dbs/summary.md" more={2} duration="0.1s" state="failed" />
        <Notice tone="failed" title="memory_write failed">
          <span className="type-mono-sm">bundle 'infra' is read-only for Archivist</span>
        </Notice>
      </TrailCall>
      <TrailCall label="Write to the research bundle instead" icon={memIcon} duration="0.5s" />
    </ActivityTrail>
  ),
};

/** A long trail: the middle folds so the newest stays in view. */
export const Long: Story = {
  args: { state: "live", title: "Write the summary", tools: memIcon },
  render: (args) => (
    <ActivityTrail {...args}>
      <TrailCall label="Search infra for benchmark notes" icon={memIcon} duration="1.1s" />
      <TrailCall label="Read the Qdrant notes" icon={memIcon} duration="0.8s" />
      <Fold label="9 more · 1 thought, 8 python runs" />
      <TrailCall label="Render the comparison table" duration="2.0s" />
      <TrailCall label="Write the summary" icon={memIcon} state="running" />
    </ActivityTrail>
  ),
};

/** Folded after the reply: one line with ›. */
export const Collapsed: Story = { args: { defaultExpanded: false } };

/** Mobile: a mini timeline. */
export const Mini: Story = { args: { title: "Worked 18.4s", counts: "3 runs", mini: { dots: ["done", "done", "done"] } } };

/** A long turn on a phone: a capped strip and a count, not a dot per call. */
export const MiniCapped: Story = {
  decorators: [(Story) => <div className="w-342">{Story()}</div>],
  args: {
    title: "Worked 35.1s",
    counts: "94 python runs (3 failed)",
    mini: { dots: ["done", "done", "done", "failed", "failed", "failed", "running"], more: 94 - 7 },
  },
};
