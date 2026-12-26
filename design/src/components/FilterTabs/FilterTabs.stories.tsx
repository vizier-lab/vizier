import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { FilterTabs } from "./FilterTabs";

const meta = {
  title: "Components/Actions & inputs/FilterTabs",
  component: FilterTabs,
  tags: ["approved"],
  parameters: { vizier: { id: "D17", replaces: null } },
} satisfies Meta<typeof FilterTabs>;

export default meta;
type Story = StoryObj<typeof meta>;

/** A filter with counts, as on Home. */
export const Default: Story = {
  args: { options: [], value: "", onChange: () => {}, "aria-label": "Filter agents" },
  render: function Render() {
    const [v, setV] = useState("all");
    return (
      <FilterTabs
        aria-label="Filter agents"
        value={v}
        onChange={setV}
        options={[
          { value: "all", label: "All", count: 48 },
          { value: "mine", label: "Mine", count: 12 },
          { value: "live", label: "Live", count: 2 },
          { value: "failed", label: "Failed", count: 1 },
        ]}
      />
    );
  },
};

/** Mode switches without counts, as drawn across the app. */
export const ModeSwitches: Story = {
  args: Default.args,
  render: function Render() {
    const sets: [string, string[]][] = [
      ["Editor mode", ["Rich", "Markdown", "Split"]],
      ["Shell", ["Local", "Docker"]],
      ["Server", ["Remote URL", "Local command"]],
      ["Range", ["7 days", "30 days", "Custom"]],
      ["View", ["Table", "Raw"]],
      ["Bundles", ["Largest", "Recently changed", "Most linked"]],
    ];
    const [state, setState] = useState<Record<string, string>>(Object.fromEntries(sets.map(([k, o]) => [k, o[0]])));
    return (
      <div className="flex flex-col items-start gap-12">
        {sets.map(([label, opts]) => (
          <FilterTabs
            key={label}
            aria-label={label}
            value={state[label]}
            onChange={(v) => setState((s) => ({ ...s, [label]: v }))}
            options={opts.map((o) => ({ value: o, label: o }))}
          />
        ))}
      </div>
    );
  },
};

/** The steps of a page that go in order: a step whose turn hasn't come can't be opened. */
export const Steps: Story = {
  args: Default.args,
  render: () => (
    <FilterTabs
      aria-label="Steps"
      value="upload"
      onChange={() => {}}
      options={[
        { value: "upload", label: "Upload" },
        { value: "choose", label: "Choose", disabled: true },
        { value: "setup", label: "Set up", disabled: true },
        { value: "review", label: "Review", disabled: true },
      ]}
    />
  ),
};

/** Across its row, for a level in Settings. */
export const Fill: Story = {
  args: Default.args,
  render: function Render() {
    const [v, setV] = useState("borrow");
    return (
      <div className="w-540 max-w-full">
        <FilterTabs
          fill
          aria-label="How far they may go"
          value={v}
          onChange={setV}
          options={[
            { value: "point", label: "Look and point" },
            { value: "click", label: "Click and type" },
            { value: "borrow", label: "Borrow the mouse" },
          ]}
        />
      </div>
    );
  },
};
