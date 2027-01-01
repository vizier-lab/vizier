import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { DecisionIcon } from "../DecisionRow/DecisionRow";
import { MockupIcon } from "../MockupCard/MockupCard";
import { RequirementIcon } from "../RequirementRow/RequirementRow";
import { OutlineLabel, OutlineLine, OutlineNext, OutlineSection } from "./SpecOutline";

const meta = {
  title: "Components/Projects/SpecOutline",
  component: OutlineSection,
  parameters: { vizier: { id: "D92", replaces: null } },
  args: { label: "Spec", open: true, onOpenChange: () => {}, onSelect: () => {}, children: null },
  decorators: [(Story) => <div className="w-260 bg-panel p-8">{Story()}</div>],
} satisfies Meta<typeof OutlineSection>;

export default meta;
type Story = StoryObj<typeof meta>;

/** The three steps, each with the documents it writes folded inside it. */
export const Documents: Story = {
  render: () => {
    const [open, setOpen] = useState(new Set(["Spec", "Mockups", "Plan"]));
    const section = (label: string) => ({
      label,
      open: open.has(label),
      onOpenChange: (on: boolean) => setOpen((now) => new Set([...now].filter((l) => l !== label).concat(on ? [label] : []))),
      onSelect: () => {},
    });
    const go = () => {};
    return (
      <nav aria-label="Spec" className="flex flex-col gap-2">
        <OutlineSection {...section("Spec")} meta="1/4 proven" current>
          <OutlineLabel>Keep my theme</OutlineLabel>
          <OutlineLine icon={<RequirementIcon status="building" />} tag="FR-001" onSelect={go}>
            The app opens in the theme the person last chose.
          </OutlineLine>
          <OutlineLine icon={<RequirementIcon status="proven" />} tag="FR-002" onSelect={go}>
            Switching keeps the person where they are.
          </OutlineLine>
          <OutlineLine onSelect={go}>Edge cases</OutlineLine>
          <OutlineSection {...section("Mockups")} meta="1/2 approved">
            <OutlineLine icon={<MockupIcon state="waiting" />} tag="US1" onSelect={go}>
              Theme picker
            </OutlineLine>
            <OutlineLine icon={<MockupIcon state="approved" />} tag="US2" current onSelect={go}>
              Reading page
            </OutlineLine>
          </OutlineSection>
        </OutlineSection>
        <OutlineSection {...section("Plan")} meta="1 to settle">
          <OutlineLabel>Key decisions</OutlineLabel>
          <OutlineLine icon={<DecisionIcon state="waiting" />} tag="AD1" onSelect={go}>
            The page picks the theme before it is drawn
          </OutlineLine>
          <OutlineLine onSelect={go}>What changes</OutlineLine>
          <OutlineLine onSelect={go}>Checks</OutlineLine>
          <OutlineSection {...section("Research")} meta={3}>
            <OutlineLine tag="D1" onSelect={go}>
              Where is the theme kept?
            </OutlineLine>
          </OutlineSection>
        </OutlineSection>
        <OutlineNext label="Tasks" meta="Waits for the plan" />
      </nav>
    );
  },
};
