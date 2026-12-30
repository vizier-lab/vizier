import type { Meta, StoryObj } from "@storybook/react-vite";
import { CollectionMark } from "./CollectionMark";

const meta: Meta<typeof CollectionMark> = {
  title: "Components/CollectionMark",
  component: CollectionMark,
  parameters: { vizier: { id: "CollectionMark", replaces: null } },
};
export default meta;
type Story = StoryObj<typeof CollectionMark>;

export const Default: Story = { args: { name: "Team models" } };
export const Medium: Story = { args: { name: "Pictures", size: "md" } };
export const Unnamed: Story = { args: { name: "" } };
