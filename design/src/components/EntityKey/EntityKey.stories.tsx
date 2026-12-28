import type { Meta, StoryObj } from "@storybook/react-vite";
import { Prose } from "../Prose";
import { EntityKey } from "./EntityKey";

const meta = {
  title: "Components/Rich text/EntityKey",
  component: EntityKey,
  tags: ["approved"],
  parameters: { vizier: { id: "X139", replaces: null } },
  args: { kind: "memory", href: "#", children: "infra/qdrant" },
} satisfies Meta<typeof EntityKey>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** Every kind, in the running text of a reply. */
export const InText: Story = {
  render: () => (
    <Prose className="max-w-480">
      <p>
        I wrote it up in <EntityKey kind="memory" href="#">infra/qdrant</EntityKey> and saved{" "}
        <EntityKey kind="artifact" href="#">migration-plan</EntityKey>. <EntityKey kind="task" href="#">weekly-report</EntityKey> will
        check it, using <EntityKey kind="skill" href="#">summarize</EntityKey> and <EntityKey kind="function" href="#">fetch_sizes</EntityKey>.
      </p>
    </Prose>
  ),
};

/** A name longer than the line is cut short. */
export const LongName: Story = {
  render: () => (
    <Prose className="w-240">
      <p>
        See <EntityKey kind="memory" href="#">vizier-framework/decisions/a-very-long-document-name</EntityKey>.
      </p>
    </Prose>
  ),
};
