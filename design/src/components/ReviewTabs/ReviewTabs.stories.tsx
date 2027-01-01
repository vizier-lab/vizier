import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { FilterTabs } from "../FilterTabs/FilterTabs";
import { ReviewTabs, type ReviewTab } from "./ReviewTabs";

const TABS: ReviewTab[] = [
  { id: "spec", label: "spec.md", title: "specs/105-dropped-clients/spec.md" },
  { id: "plan", label: "plan.md", title: "specs/105-dropped-clients/plan.md" },
  { id: "stream", label: "stream.rs", title: "crates/vizier-core/src/agents/stream.rs" },
];

const meta = {
  title: "Components/Projects/ReviewTabs",
  component: ReviewTabs,
  parameters: { vizier: { id: "D80", replaces: null } },
  args: { tabs: TABS, value: "stream", onChange: () => {}, onClose: () => {}, "aria-label": "Open files" },
  decorators: [(Story) => <div className="w-640">{Story()}</div>],
} satisfies Meta<typeof ReviewTabs>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Press a tab to open it and its × to close it. */
export const Default: Story = {
  render: (args) => {
    const [tabs, setTabs] = useState(args.tabs);
    const [value, setValue] = useState<string | null>(args.value);
    const [mode, setMode] = useState<"file" | "diff">("file");
    return (
      <ReviewTabs
        {...args}
        tabs={tabs}
        value={value}
        onChange={setValue}
        onClose={(id) => {
          const left = tabs.filter((t) => t.id !== id);
          setTabs(left);
          if (id === value) setValue(left[0]?.id ?? null);
        }}
        trailing={<FilterTabs aria-label="How the file is shown" value={mode} onChange={setMode} options={[{ value: "file", label: "File" }, { value: "diff", label: "Diff" }]} />}
      />
    );
  },
};

export const Unsaved: Story = { args: { tabs: TABS.map((t) => (t.id === "stream" ? { ...t, unsaved: true } : t)) } };

/** More than fit: the row scrolls and the switch stays. */
export const Many: Story = {
  args: {
    tabs: [...TABS, ...["stream_tests.rs", "ws.rs", "config.rs", "Readme.md", "AGENTS.md", "settings.json"].map((label) => ({ id: label, label }))],
    value: "config.rs",
    trailing: <FilterTabs aria-label="How the file is shown" value="file" onChange={() => {}} options={[{ value: "file", label: "File" }, { value: "diff", label: "Diff" }]} />,
  },
};
