import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { Button } from "../Button";
import { ProviderLogo } from "../ProviderLogo";
import { Select } from "../Select";
import { CollectionModelEditor, type CollectionModelEditorProps, type EditorChoice, type EditorModel, type EditorSlot } from "./CollectionModelEditor";

const NAMES: Record<string, string> = {
  "anthropic/sonnet": "Claude Sonnet 5.6",
  "anthropic/opus": "Claude Opus 5.6",
  "openai/gpt": "GPT-5.6",
  "groq/oss": "GPT OSS 120B",
};
const key = (c: EditorChoice) => `${c.provider}/${c.model}`;
const describe = (c: EditorChoice) => ({ name: NAMES[key(c)] ?? c.model, logo: <ProviderLogo provider={c.provider} name={c.provider} size="sm" /> });

/** Stands in for the app's picker, which loads the connected providers. */
function StoryPicker({ label, value, onChange, taken = [], look }: EditorSlot) {
  const free = Object.keys(NAMES).filter((k) => !taken.some((t) => key(t) === k));
  const pick = (k: string) => onChange({ provider: k.split("/")[0], model: k.split("/")[1] });
  if (look === "add")
    return (
      <Button size="sm" icon="plus" disabled={free.length === 0} onClick={() => pick(free[0])}>
        {label}
      </Button>
    );
  return <Select aria-label={label} placeholder="Choose a model" options={free.map((k) => ({ value: k, label: NAMES[k] }))} value={value?.model ? key(value) : undefined} onChange={pick} />;
}

const everyday: EditorModel = {
  id: "everyday",
  name: "Everyday",
  kind: "chat",
  steps: [
    { provider: "anthropic", model: "sonnet" },
    { provider: "openai", model: "gpt" },
  ],
  rules: [
    { when: "topic", topic: "writing or reviewing code", use: { provider: "anthropic", model: "opus" } },
    { when: "images", topic: null, use: { provider: "groq", model: "oss" } },
  ],
  reader: { provider: "openai", model: "gpt" },
};
const quick: EditorModel = { id: "quick", name: "Quick", kind: "chat", steps: [{ provider: "openai", model: "gpt" }], rules: [], reader: null };
const pictures: EditorModel = { id: "pictures", name: "Pictures", kind: "image", steps: [{ provider: "openai", model: "gpt" }], rules: [], reader: null };

function Stateful(props: CollectionModelEditorProps) {
  const [models, setModels] = useState(props.models);
  return (
    <div className="flex max-w-560 flex-col gap-14 p-16">
      <CollectionModelEditor {...props} models={models} onChange={setModels} />
    </div>
  );
}

const meta: Meta<typeof CollectionModelEditor> = {
  title: "Components/CollectionModelEditor",
  component: CollectionModelEditor,
  parameters: { vizier: { id: "CollectionModelEditor", replaces: null } },
  args: { models: [everyday, quick, pictures], onChange: () => {}, describe, renderPicker: (slot) => <StoryPicker {...slot} /> },
  render: (args) => <Stateful {...args} />,
};
export default meta;
type Story = StoryObj<typeof CollectionModelEditor>;

export const Closed: Story = {};
export const Open: Story = {
  args: {
    defaultOpen: 0,
    noteOf: () => ({ text: "Reads images · 1M tokens of context" }),
    ruleNoteOf: (_, n) => (n === 1 ? "Never applies: GPT OSS 120B can’t read images." : undefined),
  },
};
export const OneModel: Story = { args: { models: [quick], defaultOpen: 0 } };
export const NotChosenYet: Story = { args: { models: [{ ...quick, name: "", steps: [] }], defaultOpen: 0 } };
export const Empty: Story = { args: { models: [] } };
export const PhoneWidth: Story = { ...Open, parameters: { viewport: { defaultViewport: "mobile1" } } };
