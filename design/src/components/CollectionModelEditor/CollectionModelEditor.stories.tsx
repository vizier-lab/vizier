import type { Meta, StoryObj } from "@storybook/react-vite";
import { CollectionModelEditor } from "./CollectionModelEditor";

const meta: Meta<typeof CollectionModelEditor> = {
  title: "Components/CollectionModelEditor",
  component: CollectionModelEditor,
  parameters: { vizier: { id: "CollectionModelEditor", replaces: null } },
};
export default meta;
type Story = StoryObj<typeof CollectionModelEditor>;

const model = {
  id: "m-1",
  name: "Everyday",
  kind: "chat" as const,
  steps: [{ provider: "openai", model: "gpt-4o" }, { provider: "anthropic", model: "claude" }],
  rules: [{ when: "topic", topic: "code", use: { provider: "openai", model: "gpt-4o" } }],
  reader: { provider: "openai", model: "gpt-4o-mini" },
};

export const OneModel: Story = { args: { models: [model] } };
export const WithFallbacksRulesAndWarning: Story = {
  args: { models: [model], warnings: ["Claude is not connected here."] },
};
export const PhoneWidth: Story = { args: { models: [model], warnings: ["Reader is missing."] }, parameters: { viewport: { defaultViewport: "mobile1" } } };
