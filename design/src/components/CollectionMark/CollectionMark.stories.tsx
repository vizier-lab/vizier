import type { Meta, StoryObj } from "@storybook/react";
import { CollectionMark } from "./CollectionMark";

const meta: Meta<typeof CollectionMark> = { title: "Components/CollectionMark", component: CollectionMark };
export default meta;
type Story = StoryObj<typeof CollectionMark>;

export const Default: Story = { args: { name: "Team models" } };
export const Small: Story = { args: { name: "Everyday", size: "sm" } };
export const Large: Story = { args: { name: "Pictures", size: "lg" } };
