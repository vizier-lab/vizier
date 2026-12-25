import type { Meta, StoryObj } from "@storybook/react-vite";
import { SettingsNav } from "./SettingsNav";

const meta = {
  title: "Components/Shell/SettingsNav",
  component: SettingsNav,
  tags: ["approved"],
  parameters: { vizier: { id: "D6", replaces: "webui/app/routes/settingsRoot.tsx" }, layout: "fullscreen" },
  args: { active: "providers", hrefFor: (p) => `#${p}` },
  argTypes: { active: { control: "select", options: ["profile", "appearance", "api-keys", "providers", "users", "roles", "channels", "addons", "mcp", "secrets"] } },
  decorators: [(Story) => <div className="h-720">{Story()}</div>],
} satisfies Meta<typeof SettingsNav>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** For people who can't administer. */
export const AccountOnly: Story = { args: { active: "profile", showAdministration: false, showIntegrations: false, showGlobalSecrets: false, showCleanup: false } };

/** Someone whose role has only the cleanup permission sees that one page under Administration. */
export const CleanupOnly: Story = { args: { active: "cleanup", showAdministration: false, showIntegrations: false, showGlobalSecrets: false, showCleanup: true } };

/** Someone who sets up connections for everyone but doesn't manage their secrets. */
export const WithoutGlobalSecrets: Story = { args: { active: "mcp", showAdministration: false, showCleanup: false, showGlobalSecrets: false } };

/** Someone who only manages the global secrets. */
export const GlobalSecretsOnly: Story = { args: { active: "secrets", showAdministration: false, showIntegrations: false, showCleanup: false } };
