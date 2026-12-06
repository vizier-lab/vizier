import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { ShareList, type SharePerson } from "./ShareList";

const meta = {
  title: "Components/Actions & inputs/ShareList",
  component: ShareList,
  tags: ["approved"],
  parameters: { vizier: { id: "X21", replaces: null } },
  args: {
    people: [{ name: "ganesha", owner: true }, { name: "ana" }, { name: "rio" }],
    onRemove: () => {},
    onShare: () => {},
  },
  decorators: [(Story) => <div className="w-360">{Story()}</div>],
} satisfies Meta<typeof ShareList>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Without a level menu: every person can chat. */
export const Default: Story = {
  render: function Render(args) {
    const [people, setPeople] = useState<SharePerson[]>(args.people);
    return (
      <ShareList
        people={people}
        onRemove={(n) => setPeople(people.filter((p) => p.name !== n))}
        onShare={(n) => setPeople([...people, { name: n }])}
      />
    );
  },
};

/** Config's Sharing card: each person has a level, and new shares pick one beside Share. */
export const WithPresets: Story = {
  args: {
    people: [
      { name: "ganesha", owner: true },
      { name: "bob", preset: "chat" },
      { name: "carol", preset: "full", note: "Their role doesn’t allow choosing a model, so that part of Full has no effect." },
      { name: "dave", preset: "collaborator" },
      { name: "erin", preset: "custom" },
    ],
  },
  render: function Render(args) {
    const [people, setPeople] = useState<SharePerson[]>(args.people);
    return (
      <ShareList
        people={people}
        onRemove={(n) => setPeople(people.filter((p) => p.name !== n))}
        onShare={(n, preset) => setPeople([...people, { name: n, preset }])}
        onPresetChange={(n, preset) => setPeople(people.map((p) => (p.name === n ? { ...p, preset, note: undefined } : p)))}
      />
    );
  },
};
