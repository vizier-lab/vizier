import { useState } from "react";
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

export type CollectionModelEditorProps = {
  models: EditorModel[];
  onChange?: (models: EditorModel[]) => void;
  warnings?: string[];
  readOnly?: boolean;
};

/** Edit a collection's models, fallbacks, rules and reader. */
export function CollectionModelEditor({ models, onChange, warnings = [], readOnly }: CollectionModelEditorProps) {
  const [open, setOpen] = useState<string | null>(models[0]?.id ?? null);
  const update = (next: EditorModel[]) => onChange?.(next);
  return (
    <div className="flex flex-col gap-12">
      {warnings.map((warning) => (
        <p key={warning} role="status" className="type-small text-retrying">{warning}</p>
      ))}
      {models.map((model, index) => (
        <div key={model.id || index} className="rounded-md border border-border p-12">
          <div className="flex items-center gap-8">
            <CollectionMark name={model.name || "?"} size="sm" />
            <TextField
              aria-label="Model name"
              value={model.name}
              disabled={readOnly}
              onChange={(e) => update(models.map((m, i) => (i === index ? { ...m, name: e.target.value } : m)))}
            />
            <Button variant="ghost" onClick={() => setOpen(open === model.id ? null : model.id)}>
              {open === model.id ? "Hide" : "Edit"}
            </Button>
          </div>
          {open === model.id && (
            <div className="mt-10 flex flex-col gap-8 pl-38">
              <p className="type-small text-faint">Usual model: {model.steps[0]?.provider}/{model.steps[0]?.model}</p>
              {model.steps.slice(1).map((fallback, n) => (
                <p key={`${fallback.provider}/${fallback.model}/${n}`} className="type-small text-faint">
                  Fallback {n + 1}: {fallback.provider}/{fallback.model}
                </p>
              ))}
              {model.rules.map((rule, n) => (
                <p key={`${rule.when}/${n}`} className="type-small text-faint">
                  Rule: {rule.when}{rule.topic ? ` (${rule.topic})` : ""} → {rule.use.provider}/{rule.use.model}
                </p>
              ))}
              {model.reader && <p className="type-small text-faint">Reader: {model.reader.provider}/{model.reader.model}</p>}
            </div>
          )}
        </div>
      ))}
    </div>
  );
}
