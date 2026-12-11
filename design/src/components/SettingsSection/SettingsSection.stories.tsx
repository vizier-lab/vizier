import type { Meta, StoryObj } from "@storybook/react-vite";
import { TextField } from "../TextField/TextField";
import { SettingsSection } from "./SettingsSection";

const meta = {
  title: "Components/Layout/SettingsSection",
  component: SettingsSection,
  parameters: {
    vizier: { id: "X104", replaces: null },
    docs: { description: { component: "A section of a one-page settings form (an agent's Config, Custom creation): heading, one line, fields. Advanced is folded." } },
  },
  args: { id: "who", title: "Who it is", description: "Its name, face and what it is for.", children: <TextField label="Name" defaultValue="Archivist" /> },
  decorators: [(Story) => <div className="flex w-640 flex-col gap-24">{Story()}</div>],
} satisfies Meta<typeof SettingsSection>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

export const Page: Story = {
  render: () => (
    <>
      <SettingsSection id="who" title="Who it is" description="Its name, face and what it is for.">
        <TextField label="Name" defaultValue="Archivist" />
      </SettingsSection>
      <SettingsSection id="advanced" title="Advanced" description="Time limits and context handover." folded>
        <TextField label="Prompt timeout" mono defaultValue="60m" />
      </SettingsSection>
      <SettingsSection id="delete" title="Delete" tone="danger" description="Removes it with its memory and conversations.">
        <span />
      </SettingsSection>
    </>
  ),
};
