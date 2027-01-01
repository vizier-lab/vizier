import type { Meta, StoryObj } from "@storybook/react-vite";
import { useMemo, useState } from "react";
import { Sigil } from "../../brand/Sigil/Sigil";
import { Icon } from "../../icons/Icon";
import { Badge } from "../Badge/Badge";
import { ContextMeter } from "../ContextRing/ContextRing";
import { ConversationRow } from "../ConversationRow/ConversationRow";
import { EffortControl } from "../EffortControl/EffortControl";
import { Kbd } from "../Kbd/Kbd";
import { ListItem } from "../ListItem/ListItem";
import { ProviderLogo } from "../ProviderLogo/ProviderLogo";
import { Segment } from "../Segment/Segment";
import { Status, agentStatusLabel } from "../Status/Status";
import { bundles, conversations, manyAgents, recentAgents, type AgentItem } from "./fixtures";
import { HighlightMatch, Picker, PickerAction } from "./Picker";

const meta = {
  title: "Components/Actions & inputs/Picker",
  component: Picker,
  tags: ["approved"],
  parameters: {
    vizier: { id: "X41", replaces: "webui/app/components/ProviderModelPicker.tsx" },
    docs: {
      description: {
        component:
          "One searchable picker behind the agent, conversation, topic and bundle pickers. ↑ ↓ move, Enter selects, Esc closes, typing filters. Rows are windowed, so 1,000 items scroll like ten. Shown inline here; pass a `trigger` to make it a popover (see AgentSwitcher).",
      },
    },
  },
} satisfies Meta<typeof Picker>;

export default meta;
type Story = StoryObj<typeof meta>;

const agentRow = (a: AgentItem, { query }: { query: string }, current?: string) => (
  <ListItem
    shape="bare"
    className="w-full"
    leading={<Sigil agentId={a.id} live={a.state === "live" || a.state === "running"} size="sm" />}
    title={<HighlightMatch text={a.name} query={query} />}
    subtitle={<Status state={a.state} label={agentStatusLabel(a.state)} detail={a.detail} font="mono-xs" dot={false} />}
    trailing={
      <>
        {a.owner && <Badge tone="rank">Owner</Badge>}
        {current === a.id && <Icon name="check" size={14} title="Current agent" />}
      </>
    }
  />
);

/** The agent picker: Recent, All A–Z, what's left, Create agent. */
export const Agent: Story = {
  args: {} as never,
  render: function Render() {
    const [q, setQ] = useState("");
    const all = manyAgents.filter((a) => a.name.toLowerCase().includes(q.toLowerCase()));
    const shown = q ? all : all.slice(0, 3);
    return (
      <Picker
        label="Agents"
        search={{ placeholder: "Search agents", total: q ? `${all.length} of 1,003` : "1,003", value: q, onChange: setQ }}
        sections={q ? [{ label: "Matches", items: shown }] : [{ label: "Recent", items: recentAgents }, { label: "All · A–Z", items: shown }]}
        getKey={(a) => a.id}
        renderItem={(a, s) => agentRow(a, s, "archivist")}
        onSelect={() => {}}
        remainder={q ? undefined : `${all.length - shown.length} more · type to filter`}
        footer={<PickerAction icon="plus">Create agent</PickerAction>}
      />
    );
  },
};

/** The conversation picker: filter tabs with counts, day groups, channel icons, a live dot. */
export const Conversation: Story = {
  args: {} as never,
  render: function Render() {
    const [q, setQ] = useState("");
    const [f, setF] = useState<"all" | "webui" | "discord" | "telegram">("all");
    const items = conversations.filter((c) => (f === "all" || c.channel === f) && c.title.toLowerCase().includes(q.toLowerCase()));
    return (
      <Picker
        label="Conversations"
        width={380}
        search={{ placeholder: "Search conversations", total: 600, value: q, onChange: setQ }}
        filters={
          <>
            {(["all", "webui", "discord", "telegram"] as const).map((k) => (
              <Segment key={k} selected={f === k} onClick={() => setF(k)} count={{ all: 600, webui: 38, discord: 412, telegram: 150 }[k]}>
                {{ all: "All", webui: "WebUI", discord: "Discord", telegram: "Telegram" }[k]}
              </Segment>
            ))}
          </>
        }
        sections={[
          { label: "Today", items: items.filter((c) => c.day === "Today") },
          { label: "Yesterday", items: items.filter((c) => c.day === "Yesterday") },
          { label: "Older", items: items.filter((c) => c.day === "Older") },
        ]}
        getKey={(c) => c.id}
        renderItem={(c, { query }) => (
          <ConversationRow kind={c.channel} title={c.title} query={query} place={c.where} live={c.live} time={c.time} />
        )}
        onSelect={() => {}}
        remainder="Older conversations load as you scroll"
        footer={<PickerAction icon="plus">New conversation</PickerAction>}
      />
    );
  },
};

/** The topic picker: compact rows, and a new-topic row with Enter. */
export const Topic: Story = {
  args: {} as never,
  render: function Render() {
    const [q, setQ] = useState("perf-regression");
    const topics = [
      { name: "vector-db-review", when: "now" },
      { name: "release-0.13", when: "2 h" },
      { name: "onboarding-copy", when: "yesterday" },
    ];
    return (
      <Picker
        label="Topics"
        width={396}
        itemHeight={33}
        search={{ placeholder: "Search 214 topics", value: q, onChange: setQ }}
        sections={[{ items: topics }]}
        getKey={(t) => t.name}
        renderItem={(t) => <ListItem shape="bare" className="w-full" title={t.name} titleMono meta={t.when} />}
        onSelect={() => {}}
        footer={
          <span className="flex w-full items-center justify-between">
            <span className="type-code text-fg">+ {q || "new topic"}</span>
            <Kbd>Enter</Kbd>
          </span>
        }
      />
    );
  },
};

/** The bundle picker, with the query highlighted in each match. */
export const Bundle: Story = {
  args: {} as never,
  render: function Render() {
    const [q, setQ] = useState("proj");
    const matches = bundles.filter((b) => b.name.includes(q));
    return (
      <Picker
        label="Bundles"
        width={360}
        itemHeight={33}
        search={{ placeholder: "Search bundles", total: `${matches.length} of 1,024`, value: q, onChange: setQ }}
        sections={[
          { label: "Recent", items: matches.filter((b) => ["project-atlas", "projects/2026-q4"].includes(b.name)) },
          { label: "All matches · A–Z", items: matches },
        ]}
        getKey={(b) => b.name}
        renderItem={(b, { query }) => (
          <ListItem
            shape="bare"
            className="w-full"
            leading={<Icon name="folder" size={15} tone="muted" />}
            title={<span className="type-code text-muted"><HighlightMatch text={b.name} query={query} /></span>}
            meta={b.docs.toLocaleString("en-US")}
          />
        )}
        onSelect={() => {}}
        remainder="↑↓ to move · Enter to open"
        footer={
          <>
            <PickerAction icon="plus">New bundle</PickerAction>
            <PickerAction>All bundles →</PickerAction>
          </>
        }
      />
    );
  },
};

/** 1,000 agents, all listed: only the visible rows are in the DOM. */
export const Thousand: Story = {
  args: {} as never,
  render: function Render() {
    const [q, setQ] = useState("");
    const items = useMemo(() => manyAgents.filter((a) => a.name.toLowerCase().includes(q.toLowerCase())), [q]);
    return (
      <Picker
        label="Agents"
        search={{ placeholder: "Search agents", total: items.length.toLocaleString("en-US"), value: q, onChange: setQ }}
        sections={[{ label: "All · A–Z", items }]}
        getKey={(a) => a.id}
        renderItem={(a, s) => agentRow(a, s)}
        onSelect={() => {}}
      />
    );
  },
};

/** Server mode: each keystroke fetches, and scrolling to the end fetches the next page. */
export const ServerPaged: Story = {
  args: { label: "Agents", search: { placeholder: "Search", value: "", onChange: () => {} }, sections: [], getKey: () => "", renderItem: () => null, onSelect: () => {} },
  render: function Render(args) {
    const [q, setQ] = useState("");
    const [count, setCount] = useState(25);
    const [loading, setLoading] = useState(false);
    const all = useMemo(() => manyAgents.filter((a) => a.name.toLowerCase().includes(q.toLowerCase())), [q]);
    const shown = all.slice(0, count);
    return (
      <Picker<AgentItem>
        {...args}
        label="Agents"
        search={{ placeholder: "Search agents", value: q, onChange: (v) => { setQ(v); setCount(25); }, mode: "server", total: `${all.length} agents` }}
        sections={[{ items: shown }]}
        getKey={(a) => a.id}
        renderItem={(a, { query }) => <HighlightMatch text={a.name} query={query} />}
        onSelect={() => {}}
        loading={loading}
        onEndReached={() => {
          if (count >= all.length) return;
          setLoading(true);
          setTimeout(() => { setCount((c) => c + 25); setLoading(false); }, 400);
        }}
      />
    );
  },
};

const emptyArgs = { label: "Conversations", search: { placeholder: "Search conversations", value: "", onChange: () => {} }, sections: [], getKey: () => "", renderItem: () => null, onSelect: () => {} };

/** The first page is on its way: placeholder rows, not an empty list. */
export const FirstLoad: Story = {
  args: emptyArgs,
  render: (args) => (
    <Picker {...args} width={380} loading footer={<PickerAction icon="plus">New conversation</PickerAction>} />
  ),
};

/** Nothing to show: `empty` says why, and the footer still offers the way forward. */
export const Empty: Story = {
  args: emptyArgs,
  render: (args) => (
    <Picker
      {...args}
      width={380}
      empty={
        <>
          <span className="type-body-strong text-fg">No conversations yet</span>
          <span>Start one below.</span>
        </>
      }
      footer={<PickerAction icon="plus">New conversation</PickerAction>}
    />
  ),
};

/** A scope chip before the field, results still coming under their heading, and rows of two heights. */
export const Scoped: Story = {
  args: {} as never,
  render: function Render() {
    const [q, setQ] = useState("invoice");
    const rows = [
      { id: "1", title: "Q4 supplier invoices", excerpt: "" },
      { id: "2", title: "Accounting setup", excerpt: "…the two invoices from Hartmann still show the old VAT number…" },
    ];
    return (
      <Picker
        label="Results"
        width={520}
        keepSelection
        search={{
          placeholder: "Search",
          value: q,
          onChange: setQ,
          total: 2,
          prefix: <Badge>Pele</Badge>,
        }}
        sections={[
          { label: "Chats", items: rows },
          { label: "Memory", items: [], loading: true },
        ]}
        getKey={(r) => r.id}
        itemHeight={(r) => (r.excerpt ? 52 : 38)}
        renderItem={(r, { query }) => (
          <ListItem
            shape="bare"
            className="w-full"
            title={<HighlightMatch text={r.title} query={query} />}
            subtitle={r.excerpt ? <HighlightMatch text={r.excerpt} ranges={[[9, 17]]} /> : undefined}
          />
        )}
        onSelect={() => {}}
      />
    );
  },
};

const models = {
  anthropic: ["Claude Opus 5.6", "Claude Sonnet 5.6", "Claude Haiku 5.5", "Claude Fable 5.2"],
  openai: ["GPT-6.3 Astra", "GPT-6.3 mini"],
  google: ["Gemini 3.5 Pro", "Gemini 3.5 Flash"],
  deepseek: ["DeepSeek V4.1 Flash"],
};
type Provider = keyof typeof models;
const providerNames: Record<Provider, string> = { anthropic: "Anthropic", openai: "OpenAI", google: "Google", deepseek: "DeepSeek" };
const levels = ["Low", "Medium", "High", "XHigh", "Max"].map((label) => ({ value: label.toLowerCase(), label }));

/** The chat's model picker: a rail of providers beside the list, and the panel stays open after a
 * choice so that the thinking effort can be set. A search covers every provider. */
export const WithRail: Story = {
  args: {} as never,
  render: function Render() {
    const [q, setQ] = useState("");
    const [tab, setTab] = useState<Provider>("anthropic");
    const [model, setModel] = useState("Claude Sonnet 5.6");
    const [effort, setEffort] = useState<string>();
    const sections = useMemo(() => {
      const of = q ? (Object.keys(models) as Provider[]) : [tab];
      return [{ items: of.flatMap((p) => models[p].map((name) => ({ name, provider: p }))).filter((m) => m.name.toLowerCase().includes(q.toLowerCase())) }];
    }, [q, tab]);
    return (
      <Picker
        label="Models"
        width={400}
        maxHeight={252}
        itemHeight={36}
        header={<ContextMeter used={241000} window={1000000} className="border-b border-border" />}
        search={{ placeholder: "Search 9 models", value: q, onChange: setQ }}
        rail={{
          label: "Providers",
          items: (Object.keys(models) as Provider[]).map((p) => ({ id: p, label: providerNames[p], icon: <ProviderLogo provider={p} name={providerNames[p]} size="sm" /> })),
          value: q ? undefined : tab,
          onChange: (id) => {
            setQ("");
            setTab(id as Provider);
          },
        }}
        stayOpen
        selectedKey={model}
        sections={sections}
        getKey={(m) => m.name}
        renderItem={(m, { query }) => (
          <span className="flex min-w-0 flex-1 items-center gap-10">
            <span className="min-w-0 flex-1 truncate type-ui text-fg">
              <HighlightMatch text={m.name} query={query} />
            </span>
            {q && <span className="shrink-0 type-small text-faint">{providerNames[m.provider]}</span>}
            {m.name === model && <Icon name="check" size={14} />}
          </span>
        )}
        onSelect={(m) => setModel(m.name)}
        footer={<EffortControl levels={levels} value={effort} onChange={setEffort} onReset={effort ? () => setEffort(undefined) : undefined} />}
      />
    );
  },
};

/** In a narrow panel the list is exactly as wide as the field it opens from. */
export const AsWideAsItsTrigger: Story = {
  args: {} as never,
  render: function Render() {
    const all = ["Survive dropped clients", "Dark mode", "Share a conversation"];
    const [value, setValue] = useState(all[0]);
    const [q, setQ] = useState("");
    return (
      <div className="flex w-340 flex-col *:w-full">
        <Picker
          label="Specs"
          width="trigger"
          itemHeight={36}
          open
          trigger={
            <button type="button" className="flex h-34 w-full items-center gap-8 rounded-md border border-border well shadow-well pr-10 pl-12 text-left type-ui-medium text-fg">
              <span className="min-w-0 flex-1 truncate">{value}</span>
              <Icon name="chevron-down" size={14} tone="muted" />
            </button>
          }
          search={{ placeholder: "Find a spec", total: all.length, value: q, onChange: setQ }}
          selectedKey={value}
          sections={[{ items: all.filter((name) => name.toLowerCase().includes(q.toLowerCase())) }]}
          getKey={(name) => name}
          renderItem={(name, { query }) => (
            <span className="min-w-0 flex-1 truncate type-ui text-fg">
              <HighlightMatch text={name} query={query} />
            </span>
          )}
          onSelect={setValue}
        />
      </div>
    );
  },
};
