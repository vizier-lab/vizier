import type { Meta, StoryObj } from "@storybook/react-vite";
import { TextField } from "../TextField/TextField";
import { SettingsFold } from "../SettingsFold/SettingsFold";
import { SettingsSection } from "./SettingsSection";

const meta = {
  title: "Components/Layout/SettingsSection",
  component: SettingsSection,
  parameters: {
    vizier: { id: "X104", replaces: null },
    docs: {
      description: {
        component:
          "A section of a one-page settings form (an agent's Config, Custom creation): its name at the left, its fields at the right, stacked when the page is narrow.",
      },
    },
  },
  args: { id: "who", title: "Who it is", children: <TextField label="Name" defaultValue="Archivist" /> },
  decorators: [(Story) => <div className="flex w-760 max-w-full flex-col">{Story()}</div>],
} satisfies Meta<typeof SettingsSection>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

export const Page: Story = {
  render: () => (
    <>
      <SettingsSection id="who" title="Who it is">
        <TextField label="Name" defaultValue="Archivist" />
      </SettingsSection>
      <SettingsSection id="abilities" title="What it can do" description="It always remembers, can keep a schedule and learns skills.">
        <TextField label="Language" placeholder="Detected" />
      </SettingsSection>
      <SettingsSection id="advanced" title="Advanced">
        <SettingsFold label="Time limits, long chats, group chats, memory search">
          <TextField label="Stop a turn after" mono defaultValue="60m" />
        </SettingsFold>
      </SettingsSection>
    </>
  ),
};

export const Narrow: Story = {
  decorators: [(Story) => <div className="w-440">{Story()}</div>],
  args: { id: "abilities", title: "What it can do", description: "It always remembers, can keep a schedule and learns skills." },
};
