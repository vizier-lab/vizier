import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, userEvent, within } from "storybook/test";
import { ImportFileSection, type ImportPart } from "./ImportFileSection";

const PARTS = {
  memories: { count: 214, bytes: 1_400_000 },
  journal: { count: 61, bytes: 48_000 },
  artifacts: { count: 12, bytes: 3_300_000 },
  history: { count: 38, bytes: 6_100_000 },
};

const meta = {
  title: "Components/Agents/ImportFileSection",
  component: ImportFileSection,
  parameters: {
    vizier: { id: "X121", replaces: null },
    docs: {
      description: {
        component:
          "The import page's first section: what the file is, and a switch for each part it holds. A Vizierfile alone has no parts, so the agent starts fresh with its settings.",
      },
    },
  },
  args: {
    agentName: "Pele",
    facts: "pele.vz · 4.8 MB · Vizier 0.18.0 · 19 December 2026",
    parts: PARTS,
    chosen: ["memories", "journal", "artifacts", "history"],
    onChosen: () => {},
  },
  render: (args) => {
    const [chosen, setChosen] = useState<ImportPart[]>(args.chosen);
    return <ImportFileSection {...args} chosen={chosen} onChosen={setChosen} />;
  },
} satisfies Meta<typeof ImportFileSection>;

export default meta;
type Story = StoryObj<typeof meta>;

/** A .vz with every part, all on. */
export const Archive: Story = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const history = canvas.getByRole("switch", { name: "Chat history" });
    await userEvent.click(history);
    await expect(history).not.toBeChecked();
  },
};

/** A Vizierfile alone: nothing to choose. */
export const VizierfileOnly: Story = {
  args: { facts: "Pele.Vizierfile · 4 KB · Vizier 0.18.0", parts: {}, chosen: [], freshWith: "its settings, prompt, 2 skills and 1 function" },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByText(/Pele starts fresh/)).toBeInTheDocument();
  },
};

/** Written by a newer Vizier. */
export const FromNewerVizier: Story = {
  args: { newer: { version: "0.21.0", current: "0.18.0" } },
};

/** Only memories and the journal in the file. */
export const SomeParts: Story = {
  args: { parts: { memories: PARTS.memories, journal: PARTS.journal }, chosen: ["memories", "journal"] },
};
