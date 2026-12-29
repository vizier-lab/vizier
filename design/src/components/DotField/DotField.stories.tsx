import type { Meta, StoryObj } from "@storybook/react-vite";
import { SigilProfilesProvider } from "../../lib/SigilProfiles";
import { DotField } from "./DotField";

const meta = {
  title: "Components/Chat/DotField",
  component: DotField,
  tags: ["approved"],
  parameters: { vizier: { id: "X143", replaces: null } },
  args: { label: "Loading the page" },
  decorators: [
    (Story) => (
      <SigilProfilesProvider profiles={{ herald: { color: "magenta" } }}>
        <div className="h-240 w-396 overflow-hidden rounded-xl border border-border">{Story()}</div>
      </SigilProfilesProvider>
    ),
  ],
} satisfies Meta<typeof DotField>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Waiting for something to show. */
export const Waiting: Story = {};

/** An agent is drawing what will be here. */
export const Drawing: Story = { args: { agentId: "herald", label: "Drawing a picture" } };
