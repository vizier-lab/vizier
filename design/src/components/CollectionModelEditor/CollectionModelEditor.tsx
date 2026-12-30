import { useState, type ReactNode } from "react";
import { Button } from "../Button";
import { TextField } from "../TextField";
import { CollectionMark } from "../CollectionMark";

export type EditorModel = {
  id: string;
  name: string;
  kind: "chat" | "image";
  steps: { provider: string; model: string }[];
  rules: { when: string; topic?: string | null; use: { provider: string; model: string } }[];
  reader?: { provider: string; model: string } | null;
};

export type EditorChoice = { provider: string; model: string };

export type CollectionModelEditorProps = {
  models: EditorModel[];
  onChange?: (models: EditorModel[]) => void;
  warnings?: string[];
  readOnly?: boolean;
  renderModelPicker?: (value: EditorChoice, onChange: (next: EditorChoice) => void, kind: "chat" | "image") => ReactNode;
  onRemoveModel?: (index: number) => void;
};

const inputClass = "h-40 w-full rounded-md border border-border well px-12 type-body text-fg";

/** Edit a collection's models, fallbacks, rules and reader. */
export function CollectionModelEditor({ models, onChange, warnings = [], readOnly, renderModelPicker, onRemoveModel }: CollectionModelEditorProps) {
  const [open, setOpen] = useState<string | null>(models[0]?.id || "0");
  const update = (next: EditorModel[]) => onChange?.(next);
  const change = (index: number, patch: Partial<EditorModel>) => update(models.map((m, i) => (i === index ? { ...m, ...patch } : m)));
  const picker = (model: EditorModel, value: EditorChoice, onChange: (next: EditorChoice) => void) =>
    renderModelPicker ? renderModelPicker(value, onChange, model.kind) : <p className="type-small text-faint">{value.provider}/{value.model}</p>;
  return (
    <div className="flex flex-col gap-12">
      {warnings.map((warning) => (
        <p key={warning} role="status" className="type-small text-retrying">{warning}</p>
      ))}
      {models.length === 0 && <p className="type-ui text-muted">No models yet. Add a chat or image model below.</p>}
      {models.map((model, index) => {
        const key = model.id || `new-${index}`;
        const expanded = open === key;
        const unfinished = model.steps.some((s) => !s.provider || !s.model);
        return (
          <div key={key} className="rounded-md border border-border p-12">
            <div className="flex items-center gap-8">
              <CollectionMark name={model.name || "?"} size="sm" />
              <TextField
                aria-label="Model name"
                value={model.name}
                disabled={readOnly}
                onChange={(e) => change(index, { name: e.target.value })}
              />
              <Button variant="ghost" onClick={() => setOpen(expanded ? null : key)}>
                {expanded ? "Hide" : "Edit"}
              </Button>
              {onRemoveModel && !readOnly && (
                <Button variant="ghost" size="sm" onClick={() => onRemoveModel(index)}>Remove</Button>
              )}
            </div>
            {expanded && (
              <div className="mt-10 flex flex-col gap-10 pl-38">
                <div>
                  <p className="type-small text-faint">Usual model{model.steps.length > 1 ? ", then its fallbacks in order" : ""}</p>
                  <div className="mt-6 flex flex-col gap-8">
                    {model.steps.map((step, n) => (
                      <div key={`${step.provider}/${step.model}/${n}`} className="flex items-start gap-8">
                        <span className="mt-12 w-20 shrink-0 type-small text-faint">{n === 0 ? "Usual" : `Fallback ${n}`}</span>
                        <div className="min-w-0 flex-1">
                          {picker(model, step, (next) => change(index, { steps: model.steps.map((s, j) => (j === n ? next : s)) }))}
                        </div>
                        {renderModelPicker && n > 0 && (
                          <Button variant="ghost" size="sm" onClick={() => change(index, { steps: model.steps.filter((_, j) => j !== n) })}>Remove</Button>
                        )}
                      </div>
                    ))}
                    {renderModelPicker && !unfinished && (
                      <Button
                        variant="ghost"
                        size="sm"
                        icon="plus"
                        className="self-start"
                        onClick={() => change(index, { steps: [...model.steps, { provider: "", model: "" }] })}
                      >
                        {model.steps.length === 0 ? "Choose a model" : "Add a fallback"}
                      </Button>
                    )}
                  </div>
                </div>

                <div className="flex flex-col gap-8">
                  <p className="type-small text-faint">Rules, the first that fits wins</p>
                  {model.rules.length === 0 && <p className="type-small text-faint">None, so every message goes to the usual model.</p>}
                  {model.rules.map((rule, n) => (
                    <div key={`${rule.when}/${n}`} className="flex flex-col gap-6 rounded-md border border-border p-8">
                      <div className="flex items-center gap-8">
                        <select
                          aria-label="Rule condition"
                          value={rule.when}
                          disabled={readOnly}
                          onChange={(e) => {
                            const when = e.target.value;
                            change(index, {
                              rules: model.rules.map((r, j) => (j === n ? { ...r, when, topic: when === "topic" ? r.topic ?? "" : null } : r)),
                            });
                          }}
                          className={inputClass}
                        >
                          {model.kind === "image" ? (
                            <>
                              <option value="references">reference images are given</option>
                              <option value="topic">message is about</option>
                            </>
                          ) : (
                            <>
                              <option value="images">images are attached</option>
                              <option value="topic">message is about</option>
                              <option value="long_chat">chat is long</option>
                            </>
                          )}
                        </select>
                        {rule.when === "topic" && (
                          <input
                            aria-label="Rule topic"
                            value={rule.topic ?? ""}
                            disabled={readOnly}
                            placeholder="topic, e.g. code"
                            onChange={(e) => change(index, { rules: model.rules.map((r, j) => (j === n ? { ...r, topic: e.target.value } : r)) })}
                            className={inputClass}
                          />
                        )}
                        {!readOnly && (
                          <Button variant="ghost" size="sm" onClick={() => change(index, { rules: model.rules.filter((_, j) => j !== n) })}>Remove</Button>
                        )}
                      </div>
                      <div>{picker(model, rule.use, (next) => change(index, { rules: model.rules.map((r, j) => (j === n ? { ...r, use: next } : r)) }))}</div>
                    </div>
                  ))}
                  {!readOnly && renderModelPicker && (
                    <Button
                      variant="ghost"
                      size="sm"
                      icon="plus"
                      className="self-start"
                      onClick={() =>
                        change(index, {
                          rules: [
                            ...model.rules,
                            {
                              when: model.kind === "image" ? "references" : "images",
                              use: model.steps[0] ?? { provider: "", model: "" },
                            },
                          ],
                        })
                      }
                    >
                      Add a rule
                    </Button>
                  )}
                </div>

                <div className="flex flex-col gap-8">
                  <p className="type-small text-faint">Reader for rules that ask what a message is about</p>
                  {model.reader ? (
                    <div className="flex items-start gap-8">
                      <div className="min-w-0 flex-1">
                        {picker(model, model.reader, (next) => change(index, { reader: next }))}
                      </div>
                      {!readOnly && (
                        <Button variant="ghost" size="sm" onClick={() => change(index, { reader: null })}>Remove</Button>
                      )}
                    </div>
                  ) : (
                    !readOnly && renderModelPicker && (
                      <Button
                        variant="ghost"
                        size="sm"
                        icon="plus"
                        className="self-start"
                        onClick={() => change(index, { reader: { provider: "", model: "" } })}
                      >
                        Add a reader
                      </Button>
                    )
                  )}
                </div>
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
}
