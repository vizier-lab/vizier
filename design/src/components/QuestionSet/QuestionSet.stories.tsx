import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { TextField } from "../TextField/TextField";
import { AnsweredQuestions, ChoiceRow, ChoiceRows, ClosedQuestions, QuestionField, QuestionSetCard } from "./QuestionSet";

const meta = {
  title: "Components/Chat/QuestionSet",
  component: QuestionSetCard,
  tags: ["needs-review"],
  parameters: {
    vizier: { id: "X124", replaces: null },
    docs: {
      description: {
        component:
          "An agent's questions in the chat. Open: a bordered card, each question with its prompt and help, choices as full-width rows, and Submit, Dismiss and what is left. Answered: a short record of each question and its answer. Dismissed or withdrawn: one quiet line.",
      },
    },
  },
  args: { title: "Before I set up the deploy", onSubmit: () => {}, onDismiss: () => {}, children: null },
  decorators: [(Story) => <div className="w-560">{Story()}</div>],
} satisfies Meta<typeof QuestionSetCard>;

export default meta;
type Story = StoryObj<typeof meta>;

function Open({ error }: { error?: boolean }) {
  const [env, setEnv] = useState("staging");
  const [checks, setChecks] = useState(["lint", "tests"]);
  const [post, setPost] = useState<boolean>();
  const toggle = (v: string) => setChecks((c) => (c.includes(v) ? c.filter((x) => x !== v) : [...c, v]));
  return (
    <QuestionSetCard
      title="Before I set up the deploy"
      description="Pick what fits; you can change it later in the workflow file."
      onSubmit={() => {}}
      onDismiss={() => {}}
      remaining={post === undefined ? "1 left" : undefined}
    >
      <QuestionField prompt="Which environment should it deploy to?">
        <ChoiceRows>
          <ChoiceRow kind="radio" name="env" label="Staging" checked={env === "staging"} onChange={() => setEnv("staging")} />
          <ChoiceRow kind="radio" name="env" label="Production" checked={env === "production"} onChange={() => setEnv("production")} />
        </ChoiceRows>
      </QuestionField>
      <QuestionField prompt="Which checks must pass first?" help="Pick any.">
        <ChoiceRows>
          <ChoiceRow kind="check" label="Lint" checked={checks.includes("lint")} onChange={() => toggle("lint")} />
          <ChoiceRow kind="check" label="Tests" checked={checks.includes("tests")} onChange={() => toggle("tests")} />
          <ChoiceRow kind="check" label="Build the WebUI" description="slow, ~4 min" checked={checks.includes("build")} onChange={() => toggle("build")} />
        </ChoiceRows>
      </QuestionField>
      <QuestionField prompt="Post to #deploys when it finishes?" error={error && post === undefined ? "Pick one to send your answers." : undefined}>
        <ChoiceRows pair>
          <ChoiceRow kind="radio" name="post" label="Yes" checked={post === true} onChange={() => setPost(true)} />
          <ChoiceRow kind="radio" name="post" label="No" checked={post === false} onChange={() => setPost(false)} />
        </ChoiceRows>
      </QuestionField>
      <QuestionField prompt="Anything else I should know?" optional htmlFor="story-note">
        <TextField id="story-note" placeholder="e.g. a branch to skip" />
      </QuestionField>
    </QuestionSetCard>
  );
}

export const Pending: Story = { render: () => <Open /> };

/** After Submit with a required question unanswered: the error is on that question. */
export const MissingAnswer: Story = { render: () => <Open error /> };

export const Answered: Story = {
  render: () => (
    <AnsweredQuestions
      title="Before I set up the deploy"
      byline="Answered by Ganesha"
      rows={[
        { key: "env", prompt: "Which environment should it deploy to?", answer: "Staging" },
        { key: "checks", prompt: "Which checks must pass first?", answer: "Lint, Tests" },
        { key: "post", prompt: "Post to #deploys when it finishes?", answer: "Yes" },
        { key: "note", prompt: "Anything else I should know?", answer: null },
      ]}
    />
  ),
};

export const DismissedAndWithdrawn: Story = {
  render: () => (
    <div className="flex flex-col gap-6">
      <ClosedQuestions title="Before I set up the deploy" state="dismissed" />
      <ClosedQuestions title="Which region?" state="withdrawn" />
    </div>
  ),
};
