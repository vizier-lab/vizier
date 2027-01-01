import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, userEvent, waitFor, within } from "storybook/test";
import { ApprovalBody } from "../ApprovalCard/ApprovalCard";
import { ChoiceRow, ChoiceRows, QuestionField, QuestionSetCard } from "../QuestionSet/QuestionSet";
import { SettingsBody } from "../SettingsCard/SettingsCard";
import { AnswerDock } from "./AnswerDock";

const permission = <ApprovalBody docked target={'git commit -m "fix(stream): evict lagged subscribers"'} reason="Commits ask under balanced." rule="commit" onAnswer={() => {}} />;

const meta = {
  title: "Components/Projects/AnswerDock",
  component: AnswerDock,
  parameters: { vizier: { id: "D88", replaces: null } },
  args: { id: "a", icon: "shield-question", title: "Commit the changes?", onSmallChange: () => {}, onView: () => {}, children: permission },
  decorators: [(Story) => <div className="w-640">{Story()}</div>],
} satisfies Meta<typeof AnswerDock>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Permission: Story = {};

/** Out of the way of the file behind it. */
export const Small: Story = { args: { small: true, count: 3 } };

export const Question: Story = {
  args: {
    icon: "question",
    title: "Should a dropped client be told why?",
    children: (
      <QuestionSetCard bare onSubmit={() => {}} onDismiss={() => {}}>
        <QuestionField prompt="When its queue is full">
          <ChoiceRows>
            <ChoiceRow kind="radio" name="why" label="Send a reason" />
            <ChoiceRow kind="radio" name="why" label="Close quietly" />
          </ChoiceRows>
        </QuestionField>
      </QuestionSetCard>
    ),
  },
};

export const Settings: Story = {
  args: {
    icon: "sliders",
    title: ".vizier/settings.json changed",
    children: (
      <SettingsBody changes={["Allows shell:cargo * without asking"]} onReview={() => {}} onAccept={() => {}}>
        The old rules hold until you accept. A command you allow can still write outside the folder.
      </SettingsBody>
    ),
  },
};

const ASKED = ["git commit", "git push"];

function Queue() {
  const [answered, setAnswered] = useState(0);
  const target = ASKED[answered];
  return target ? (
    <AnswerDock id={target} icon="shield-question" title={`Run ${target}?`} count={ASKED.length - answered} onSmallChange={() => {}} onView={() => {}}>
      <ApprovalBody docked target={target} reason="It asks under balanced." onAnswer={() => setAnswered(answered + 1)} />
    </AnswerDock>
  ) : (
    <p className="type-ui text-muted">Nothing waits.</p>
  );
}

/** The next request takes the place of the one answered, and a second press of a double-click never answers it. */
export const OneAtATime: Story = {
  render: () => <Queue />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await userEvent.dblClick(canvas.getByRole("button", { name: "Allow once" }));
    await expect(canvas.getByText("Run git push?")).toBeVisible();
    await waitFor(() => expect(canvas.getByRole("button", { name: "Allow once" })).toBeVisible());
  },
};
