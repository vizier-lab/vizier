import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { ProjectTree } from "./ProjectTree";

const none = () => {};

const meta = {
  title: "Components/Projects/ProjectTree",
  component: ProjectTree,
  parameters: { vizier: { id: "D87", replaces: null } },
  args: {
    projects: [
      {
        id: "p1",
        name: "vizier",
        folder: "~/projects/vizier",
        branch: "master",
        branches: [
          { name: "master", sessions: [{ key: "a", title: "Fix typo in the readme", href: "#a" }, { key: "b", title: "Retry failed webhooks", href: "#b", status: "broken", fact: "2/3" }] },
          { name: "fix-stream-backpressure", worktree: true, sessions: [{ key: "c", title: "Survive dropped clients", href: "#c", active: true, live: true, status: "waiting", fact: "2/4" }] },
        ],
      },
      { id: "p2", name: "dummyplug", folder: "~/projects/dummyplug", branch: "main", branches: [{ name: "main", sessions: [] }] },
    ],
    expanded: new Set(["p1"]),
    onToggle: none,
    onOpenProject: none,
    onNewSession: none,
    onDeleteSession: none,
  },
  decorators: [(Story) => <div className="w-256 bg-shell p-8">{Story()}</div>],
} satisfies Meta<typeof ProjectTree>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {
  render: (args) => {
    const [open, setOpen] = useState(args.expanded);
    const toggle = (id: string, on: boolean) => {
      const next = new Set(open);
      if (on) next.add(id);
      else next.delete(id);
      setOpen(next);
    };
    return <ProjectTree {...args} expanded={open} onToggle={toggle} />;
  },
};

/** Replies nobody has read yet. */
export const Unread: Story = {
  args: { projects: [{ id: "p1", name: "vizier", branches: [{ name: "master", sessions: [{ key: "a", title: "Fix typo", href: "#a", unread: 2 }] }] }] },
};

/** A folder without git. */
export const NoGit: Story = {
  args: { projects: [{ id: "p1", name: "pacman", branches: [{ name: "", sessions: [{ key: "a", title: "Build the maze", href: "#a" }] }] }] },
};
