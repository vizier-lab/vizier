import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { SecretPicker } from "../SecretPicker/SecretPicker";
import { KeyValueEditor } from "./KeyValueEditor";

const meta = {
  title: "Components/Actions & inputs/KeyValueEditor",
  component: KeyValueEditor,
  tags: ["approved"],
  parameters: { vizier: { id: "X20", replaces: null } },
  args: { label: "Environment", value: [{ key: "DATABASE_URL", value: "postgres://archivist@db/vizier" }], onChange: () => {} },
  decorators: [(Story) => <div className="w-440 max-w-full">{Story()}</div>],
} satisfies Meta<typeof KeyValueEditor>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Adding an MCP server. */
export const Default: Story = {
  render: function Render(args) {
    const [v, setV] = useState(args.value);
    return <KeyValueEditor {...args} value={v} onChange={setV} />;
  },
};

export const Empty: Story = { args: { value: [] } };

const refers = (value: string) => value.includes("${");
const secrets = {
  label: "Headers",
  addLabel: "Add header",
  value: [
    { key: "Authorization", value: "Bearer ${secret:LINEAR_TOKEN}" },
    { key: "X-Workspace", value: "acme-0123" },
  ],
  isPlain: refers,
  note: ({ value }: { value: string }) =>
    refers(value) && (
      <>
        Uses <span className="type-code">LINEAR_TOKEN</span>, one of Archivist’s secrets.
      </>
    ),
};

/** A value that refers to a stored secret is shown as typed, and says which one it uses. */
export const WithSecrets: Story = {
  args: secrets,
  render: function Render(args) {
    const [v, setV] = useState(args.value);
    return (
      <KeyValueEditor
        {...args}
        value={v}
        onChange={setV}
        action={({ setValue }) => <SecretPicker names={["LINEAR_TOKEN", "NOTION_KEY"]} onPick={(name) => setValue(`\${secret:${name}}`)} onAdd={() => {}} />}
      />
    );
  },
};

/** At a phone's width. */
export const Narrow: Story = { ...WithSecrets, decorators: [(Story) => <div className="w-280">{Story()}</div>] };

/** For someone who may not manage the secret: all they can do is take it out. */
export const ReadOnly: Story = { args: { ...secrets, readOnly: true, canRemove: ({ value }) => refers(value) } };
