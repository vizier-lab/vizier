import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { fn } from "storybook/test";
import { AddedAddonList, AddonCatalogue, type CatalogueEntry } from "./AddonCatalogue";

const ALL: CatalogueEntry[] = [
  { kind: "http", name: "HTTP", description: "Fetch webpages and call HTTP APIs, so the agent can read and post to the web", state: "added" },
  { kind: "office", name: "Office", description: "Read and create Word, Excel and PDF files", state: "added" },
  { kind: "brave_search", name: "Brave Search", description: "Search the web and the news with Brave Search", state: "setup" },
  { kind: "searxng", name: "SearXNG", description: "Search the web and the news through a SearXNG instance", state: "setup" },
  { kind: "shell", name: "Shell", description: "Run commands on the machine running Vizier, starting in its home directory", state: "add" },
  { kind: "metavizier", name: "Metavizier", description: "Create and manage other agents for the person talking to this one", state: "setup" },
];

const meta = {
  title: "Components/Integrations/AddonCatalogue",
  component: AddonCatalogue,
  parameters: {
    vizier: { id: "X106", replaces: null },
    docs: {
      description: {
        component:
          "Choosing addons while creating an agent: only the chosen ones are listed on the page, and Add addon opens the whole catalogue with a search. An addon with settings opens its own form.",
      },
    },
  },
  args: { open: true, onClose: fn(), onPick: fn(), addons: ALL },
} satisfies Meta<typeof AddonCatalogue>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Catalogue: Story = {};

export const Added: Story = {
  render: () => (
    <div className="w-560">
      <AddedAddonList addons={ALL.filter((a) => a.state === "added")} onOpen={fn()} onRemove={fn()} onAdd={fn()} />
    </div>
  ),
};

export const NoneAdded: Story = {
  render: () => (
    <div className="w-560">
      <AddedAddonList addons={[]} onOpen={fn()} onRemove={fn()} onAdd={fn()} />
    </div>
  ),
};

export const Together: Story = {
  render: function Render() {
    const [list, setList] = useState(ALL);
    const [open, setOpen] = useState(false);
    const added = list.filter((a) => a.state === "added");
    return (
      <div className="w-560">
        <AddedAddonList
          addons={added}
          onOpen={fn()}
          onRemove={(kind) => setList((l) => l.map((a) => (a.kind === kind ? { ...a, state: "add" } : a)))}
          onAdd={() => setOpen(true)}
        />
        <AddonCatalogue open={open} onClose={() => setOpen(false)} addons={list} onPick={(kind) => setList((l) => l.map((a) => (a.kind === kind ? { ...a, state: "added" } : a)))} />
      </div>
    );
  },
};
