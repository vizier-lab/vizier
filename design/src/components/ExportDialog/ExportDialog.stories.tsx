import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, userEvent, within } from "storybook/test";
import { Button } from "../Button/Button";
import { ExportDialog, type ExportFacts } from "./ExportDialog";

const PELE: ExportFacts = {
  parts: {
    memories: { count: 214, bytes: 1_400_000 },
    journal: { count: 61, bytes: 48_000 },
    artifacts: { count: 12, bytes: 3_300_000 },
    history: { count: 38, bytes: 6_100_000 },
  },
  schedules: 2,
  triggers: 1,
  integrations: 2,
  secrets: 1,
  historyAllowed: true,
  otherAuthors: 3,
};

const meta = {
  title: "Components/Agents/ExportDialog",
  component: ExportDialog,
  parameters: {
    vizier: { id: "X120", replaces: null },
    docs: {
      description: {
        component:
          "Config › Export…: what always goes in the file in one line, a switch for each thing that can come along, and the file it saves. With every part off it saves a Vizierfile alone.",
      },
    },
  },
  args: { open: true, agentName: "Pele", agentId: "pele", facts: PELE, onExport: () => {}, onCancel: () => {} },
} satisfies Meta<typeof ExportDialog>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Memories, journal and artifacts start on; history, schedules and triggers start off. */
export const Default: Story = {
  play: async () => {
    const page = within(document.body);
    await expect(page.getByRole("switch", { name: "Memories" })).toBeChecked();
    await expect(page.getByRole("switch", { name: "Chat history" })).not.toBeChecked();
    await expect(page.getByText("pele.vz")).toBeInTheDocument();
  },
};

/** History on: the line on other people's words appears. */
export const WithHistory: Story = {
  play: async () => {
    const page = within(document.body);
    await userEvent.click(page.getByRole("switch", { name: "Chat history" }));
    await expect(page.getByText(/3 other people wrote to Pele/)).toBeInTheDocument();
  },
};

/** The person's role can't share conversations, so history can't be switched on. */
export const HistoryNotAllowed: Story = {
  args: { facts: { ...PELE, historyAllowed: false, historyReason: "Your role can't share conversations" } },
  play: async () => {
    const page = within(document.body);
    await expect(page.getByRole("switch", { name: "Chat history" })).toBeDisabled();
    await expect(page.getByText("Your role can't share conversations")).toBeInTheDocument();
  },
};

/** Every part off: a Vizierfile alone. */
export const VizierfileOnly: Story = {
  play: async () => {
    const page = within(document.body);
    for (const name of ["Memories", "Learning journal", "Artifacts"]) {
      await userEvent.click(page.getByRole("switch", { name }));
    }
    await expect(page.getByText("Pele.Vizierfile")).toBeInTheDocument();
  },
};

/** The counts are still loading. */
export const Loading: Story = { args: { facts: undefined } };

/** The file is being made. */
export const Packing: Story = { args: { packing: true } };

/** From Config's Export section. */
export const FromConfig: Story = {
  args: { open: false },
  render: (args) => {
    const [open, setOpen] = useState(true);
    const [packing, setPacking] = useState(false);
    return (
      <>
        <Button icon="download" onClick={() => setOpen(true)}>
          Export…
        </Button>
        <ExportDialog
          {...args}
          open={open}
          packing={packing}
          onCancel={() => {
            setOpen(false);
            setPacking(false);
          }}
          onExport={() => {
            setPacking(true);
            setTimeout(() => {
              setOpen(false);
              setPacking(false);
            }, 1500);
          }}
        />
      </>
    );
  },
};
