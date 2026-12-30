import { useState, type ReactNode } from "react";
import { cx } from "../../lib/cx";
import { Button } from "../Button";
import { EntryList } from "../EntryList";
import { EntryRow } from "../EntryRow";
import { IconButton } from "../IconButton";
import { Select } from "../Select";
import { TextField } from "../TextField";

export type EditorChoice = { provider: string; model: string };

export type EditorModel = {
  id: string;
  name: string;
  kind: "chat" | "image";
  steps: EditorChoice[];
  rules: { when: string; topic?: string | null; use: EditorChoice }[];
  reader?: EditorChoice | null;
};

/** One place a real model is chosen; the caller draws the picker for it. */
export type EditorSlot = {
  /** Names the control: "Usual model", "Model for rule 2". */
  label: string;
  kind: "chat" | "image";
  value?: EditorChoice;
  onChange: (next: EditorChoice) => void;
  /** Already in the list, so not offered again. */
  taken?: EditorChoice[];
  /** `add` is a small button that appends, `field` shows the choice it holds. */
  look: "field" | "add";
};

export type EditorNote = { text: string; waiting?: boolean };

export type CollectionModelEditorProps = {
  models: EditorModel[];
  onChange: (models: EditorModel[]) => void;
  renderPicker: (slot: EditorSlot) => ReactNode;
  /** A real model's name and logo, for the closed rows. */
  describe: (choice: EditorChoice) => { name: string; logo?: ReactNode };
  /** What the usual model and its fallbacks can do, or which of them is skipped and when. */
  noteOf?: (model: EditorModel) => EditorNote | undefined;
  /** Why a rule never applies, or is passed over. */
  ruleNoteOf?: (model: EditorModel, rule: number) => string | undefined;
  /** The model that is open at first. */
  defaultOpen?: number;
};

const WHEN = {
  chat: [
    { value: "topic", label: "The message is about…" },
    { value: "images", label: "Images are attached" },
    { value: "long_chat", label: "The chat passes 200k tokens" },
  ],
  image: [
    { value: "topic", label: "The picture is about…" },
    { value: "references", label: "Reference images are given" },
  ],
};

const count = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
const without = <T,>(list: T[], at: number) => list.filter((_, i) => i !== at);
const replaced = <T,>(list: T[], at: number, next: T) => list.map((item, i) => (i === at ? next : item));
const swapped = <T,>(list: T[], a: number, b: number) => list.map((item, i) => (i === a ? list[b] : i === b ? list[a] : item));

/** A collection's models: one row each, which opens into its name, rules, usual model and fallbacks. */
export function CollectionModelEditor({ models, onChange, renderPicker, describe, noteOf, ruleNoteOf, defaultOpen }: CollectionModelEditorProps) {
  const [open, setOpen] = useState<number | null>(defaultOpen ?? null);
  const add = (kind: EditorModel["kind"]) => {
    onChange([...models, { id: "", name: "", kind, steps: [], rules: [], reader: null }]);
    setOpen(models.length);
  };

  return (
    <>
      {models.length === 0 ? (
        <p className="type-ui text-muted">No models yet.</p>
      ) : (
        <EntryList aria-label="Models">
          {models.map((model, index) => {
            const shown = open === index;
            const facts = [
              model.kind === "image" && "Images",
              model.rules.length > 0 && count(model.rules.length, "rule"),
              model.steps.length > 1 && count(model.steps.length - 1, "fallback"),
            ].filter(Boolean);
            return (
              <EntryRow
                key={index}
                lead={model.steps[0] && describe(model.steps[0]).logo}
                name={model.name.trim() || "Unnamed"}
                detail={shown ? undefined : model.steps.map((s) => describe(s).name).join(", then ") || "No model chosen"}
                fact={shown || facts.length === 0 ? undefined : facts.join(" · ")}
                open={shown}
                onOpenChange={(next) => setOpen(next ? index : null)}
                className={cx(shown && "rounded-md bg-surface")}
              >
                <ModelBody
                  model={model}
                  onChange={(next) => onChange(replaced(models, index, next))}
                  onRemove={() => {
                    onChange(without(models, index));
                    setOpen(null);
                  }}
                  renderPicker={renderPicker}
                  note={noteOf?.(model)}
                  ruleNoteOf={ruleNoteOf}
                />
              </EntryRow>
            );
          })}
        </EntryList>
      )}
      <div className={cx("flex flex-wrap gap-8", models.length > 0 && "mt-6")}>
        <Button icon="plus" onClick={() => add("chat")}>
          Add chat model
        </Button>
        <Button icon="plus" onClick={() => add("image")}>
          Add image model
        </Button>
      </div>
    </>
  );
}

type BodyProps = Pick<CollectionModelEditorProps, "renderPicker" | "ruleNoteOf"> & {
  model: EditorModel;
  onChange: (next: EditorModel) => void;
  onRemove: () => void;
  note?: EditorNote;
};

function ModelBody({ model, onChange, onRemove, renderPicker, note, ruleNoteOf }: BodyProps) {
  const { kind, steps, rules } = model;
  const image = kind === "image";
  const set = (patch: Partial<EditorModel>) => onChange({ ...model, ...patch });
  const setRule = (at: number, patch: Partial<EditorModel["rules"][number]>) => set({ rules: replaced(rules, at, { ...rules[at], ...patch }) });

  return (
    <>
      <TextField label="Name" value={model.name} maxLength={64} placeholder={image ? "Pictures" : "Everyday"} onChange={(e) => set({ name: e.target.value })} />

      <Group title="Rules, the first that fits wins">
        {rules.length === 0 ? (
          <p className="type-small text-faint">None, so every {image ? "picture" : "message"} goes to the usual model.</p>
        ) : (
          <ol className="flex flex-col gap-16">
            {rules.map((rule, n) => {
              const warning = ruleNoteOf?.(model, n);
              return (
                <Numbered key={n} n={n + 1}>
                  <div className="flex min-w-0 flex-1 flex-col gap-8">
                    <div className="flex flex-col gap-8 @min-[480px]:flex-row">
                      <Select
                        aria-label={`When rule ${n + 1} applies`}
                        className="min-w-0 flex-1"
                        options={WHEN[kind]}
                        value={rule.when}
                        onChange={(when) => setRule(n, { when, topic: when === "topic" ? (rule.topic ?? "") : null })}
                      />
                      {rule.when === "topic" && (
                        <TextField
                          aria-label={image ? "What the picture is about" : "What the message is about"}
                          className="min-w-0 flex-1"
                          value={rule.topic ?? ""}
                          maxLength={200}
                          placeholder={image ? "logos or posters with text" : "writing or reviewing code"}
                          onChange={(e) => setRule(n, { topic: e.target.value })}
                        />
                      )}
                    </div>
                    <div className="flex items-center gap-8">
                      <span className="shrink-0 type-ui text-muted">use</span>
                      <Slot>{renderPicker({ label: `Model for rule ${n + 1}`, kind, value: rule.use, onChange: (use) => setRule(n, { use }), look: "field" })}</Slot>
                      <Order what={`rule ${n + 1}`} at={n} of={rules.length} onMove={(to) => set({ rules: swapped(rules, n, to) })} onRemove={() => set({ rules: without(rules, n) })} />
                    </div>
                    {warning && <p className="type-small text-retrying">{warning}</p>}
                  </div>
                </Numbered>
              );
            })}
          </ol>
        )}
        <Button size="sm" icon="plus" className="self-start" onClick={() => set({ rules: [...rules, { when: "topic", topic: "", use: { provider: "", model: "" } }] })}>
          Add rule
        </Button>
      </Group>

      {rules.some((r) => r.when === "topic") && (
        <Group title={image ? "Requests are read by" : "Messages are read by"}>
          <Slot>{renderPicker({ label: "Model that reads them", kind: "chat", value: model.reader ?? undefined, onChange: (reader) => set({ reader }), look: "field" })}</Slot>
          <p className="max-w-[60ch] type-small text-faint">
            {image
              ? "It sees what the agent asks to be drawn, which adds a moment and a small cost each time. When it isn’t sure, the usual model draws."
              : "It sees the message and the few before it, which adds a moment and a small cost each time. When it isn’t sure, the usual model answers."}
          </p>
        </Group>
      )}

      <Group title={steps.length > 1 ? "Usual model, then its fallbacks in order" : "Usual model"}>
        {steps.length === 0 ? (
          <Slot>{renderPicker({ label: "Usual model", kind, onChange: (step) => set({ steps: [step] }), look: "field" })}</Slot>
        ) : (
          <ol className="flex flex-col gap-8">
            {steps.map((step, n) => {
              const what = n === 0 ? "Usual model" : `Fallback ${n}`;
              const picker = (
                <Slot>{renderPicker({ label: what, kind, value: step, taken: without(steps, n), onChange: (next) => set({ steps: replaced(steps, n, next) }), look: "field" })}</Slot>
              );
              // A number and the order buttons mean nothing while there is only one.
              if (steps.length === 1) return <li key={n} className="flex">{picker}</li>;
              return (
                <Numbered key={n} n={n + 1}>
                  <div className="flex min-w-0 flex-1 items-center gap-8">
                    {picker}
                    <Order what={what.toLowerCase()} at={n} of={steps.length} onMove={(to) => set({ steps: swapped(steps, n, to) })} onRemove={() => set({ steps: without(steps, n) })} />
                  </div>
                </Numbered>
              );
            })}
          </ol>
        )}
        {note && <p className={cx("type-small", note.waiting ? "text-retrying" : "text-faint")}>{note.text}</p>}
      </Group>

      <div className="flex flex-wrap items-center justify-between gap-8">
        {steps.length > 0 ? (
          renderPicker({ label: "Add a fallback", kind, taken: steps, onChange: (step) => set({ steps: [...steps, step] }), look: "add" })
        ) : (
          <span />
        )}
        <Button variant="danger" size="sm" onClick={onRemove}>
          Remove from collection
        </Button>
      </div>
    </>
  );
}

function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div role="group" aria-label={title} className="flex min-w-0 flex-col gap-8">
      <p className="type-ui-medium text-soft">{title}</p>
      {children}
    </div>
  );
}

/** Gives a picker the width left in its row. */
const Slot = ({ children }: { children: ReactNode }) => <div className="flex min-w-0 flex-1 flex-col">{children}</div>;

/** One step of an order: its number stays level with the first control. */
function Numbered({ n, children }: { n: number; children: ReactNode }) {
  return (
    <li className="flex min-w-0 gap-10">
      <span aria-hidden className="flex h-40 w-14 shrink-0 items-center justify-end type-mono-sm text-faint">
        {n}
      </span>
      {children}
    </li>
  );
}

function Order({ what, at, of, onMove, onRemove }: { what: string; at: number; of: number; onMove: (to: number) => void; onRemove: () => void }) {
  const button = "pointer-coarse:size-34";
  return (
    <div className="flex shrink-0 items-center">
      {of > 1 && (
        <>
          <IconButton variant="ghost" size="sm" icon="arrow-up" className={button} aria-label={`Move ${what} up`} title="Move up" disabled={at === 0} onClick={() => onMove(at - 1)} />
          <IconButton variant="ghost" size="sm" icon="arrow-down" className={button} aria-label={`Move ${what} down`} title="Move down" disabled={at === of - 1} onClick={() => onMove(at + 1)} />
        </>
      )}
      <IconButton variant="ghost" size="sm" icon="close" className={button} aria-label={`Remove ${what}`} title="Remove" onClick={onRemove} />
    </div>
  );
}
