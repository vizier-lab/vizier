import { Children, useState, type HTMLAttributes, type ReactNode } from "react";
import { cx } from "../../lib/cx";
import { CodeBlock, type CodeLine } from "../CodeBlock/CodeBlock";
import { Eyebrow } from "../Eyebrow/Eyebrow";
import { TextLink } from "../TextLink/TextLink";

export type RunDetailProps = {
  /** What the model said the script was for. */
  description?: ReactNode;
  code: string;
  /** The script, highlighted. Left out, the source is drawn plain. */
  codeTokens?: CodeLine[];
  /** ScriptCalls made from inside the script. */
  calls?: ReactNode;
  callCount?: number;
  /** What the script printed. */
  output?: string;
  /** What it returned. */
  result?: string;
  /** The result, highlighted as JSON. */
  resultTokens?: CodeLine[];
  /** A raised exception: shows the traceback block instead of a result. */
  traceback?: { where: string; message: string; full?: string };
  /** A sandbox limit stopped it: amber, which limit and how far it got. */
  limit?: { title: ReactNode; detail: ReactNode };
} & HTMLAttributes<HTMLDivElement>;

function Section({ label, children }: { label: ReactNode; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-8">
      <Eyebrow as="h4">{label}</Eyebrow>
      {children}
    </section>
  );
}

/**
 * Everything a python run did (X48): first the calls it made, then any error or limit that stopped
 * it; the script itself, what it printed and returned, on request.
 */
export function RunDetail({
  description,
  code,
  codeTokens,
  calls,
  callCount,
  output,
  result,
  resultTokens,
  traceback,
  limit,
  className,
  ...rest
}: RunDetailProps) {
  const [full, setFull] = useState(false);
  const [script, setScript] = useState(false);
  const lines = code.replace(/\n$/, "").split("\n").length;
  return (
    <div className={cx("flex flex-col gap-12", className)} {...rest}>
      {description && <p className="type-ui-para text-soft">{description}</p>}
      {Children.count(calls) > 0 && (
        <div aria-label={callCount != null ? `${callCount} calls inside` : "Calls inside"} className="flex flex-col border-l border-border pl-12">
          {calls}
        </div>
      )}
      {traceback && (
        <div role="alert" className="flex flex-col gap-4 rounded-md border border-failed-line bg-failed-bg px-12 py-10">
          <pre className="whitespace-pre-wrap break-words type-code-block text-soft">
            {full && traceback.full ? traceback.full : traceback.where}
          </pre>
          <p className="type-code text-failed">{traceback.message}</p>
          {traceback.full && (
            <div>
              <TextLink onClick={() => setFull(!full)} aria-expanded={full}>
                {full ? "Hide full traceback" : "Show full traceback"}
              </TextLink>
            </div>
          )}
        </div>
      )}
      {limit && (
        <div role="status" className="flex items-start gap-8 rounded-md border border-retrying-line bg-retrying-bg px-12 py-10">
          <span aria-hidden className="mt-6 size-7 shrink-0 rounded-pill bg-retrying" />
          <div className="flex flex-col gap-2">
            <p className="type-ui-medium text-fg">{limit.title}</p>
            <p className="type-mono-sm text-muted">{limit.detail}</p>
          </div>
        </div>
      )}
      <div>
        <TextLink onClick={() => setScript(!script)} aria-expanded={script}>
          {script ? "Hide script" : `Show script · ${lines} lines`}
        </TextLink>
      </div>
      {script && (
        <div className="flex flex-col gap-16">
          <Section label="Code">
            <CodeBlock code={code} tokens={codeTokens} language="python" lineNumbers />
          </Section>
          {output && (
            <Section label={`Output · ${output.replace(/\n$/, "").split("\n").length} lines`}>
              <pre className="whitespace-pre-wrap break-words rounded-md bg-ground px-12 py-10 type-code-block text-soft">{output}</pre>
            </Section>
          )}
          {result && !traceback && (
            <Section label="Result">
              <CodeBlock code={result} tokens={resultTokens} language="json" />
            </Section>
          )}
        </div>
      )}
    </div>
  );
}
