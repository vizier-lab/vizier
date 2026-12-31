import { memo, useEffect, useRef, type HTMLAttributes, type KeyboardEvent } from "react";
import { cx } from "../../lib/cx";
import { CODE_TONE_CLASS, type CodeLine } from "../CodeBlock/CodeBlock";

/** What happened to a line since the last commit. `del`: lines were removed just above it. */
export type SourceMark = "add" | "mod" | "del";

export type SourceViewProps = {
  code: string;
  /** Highlighted, one entry per line, as `CodeBlock` takes them. Without it the source is drawn plain. */
  tokens?: CodeLine[];
  /** Changed lines, by number from 1. */
  marks?: Readonly<Record<number, SourceMark>>;
  /** Lines to point at, both included: where a quote was taken from. It scrolls to the first. */
  highlight?: readonly [number, number];
  /** Given, the text can be edited. The host keeps the value and saves it. */
  onChange?: (value: string) => void;
  /** Spaces inserted by Tab. */
  tabSize?: number;
  /** What it shows, for assistive tech: the file's path. */
  label: string;
} & Omit<HTMLAttributes<HTMLDivElement>, "onChange">;

const MARK: Record<SourceMark, string> = { add: "bg-live", mod: "bg-retrying", del: "bg-failed" };
const SAID: Record<SourceMark, string> = { add: "Added", mod: "Changed", del: "Lines removed above" };
// The drawn text and the field over it must break lines alike, or the caret drifts from the letters.
const TEXT = "whitespace-pre-wrap [overflow-wrap:anywhere] type-code-block";

const Line = memo(function Line({ line, no, mark, lit }: { line: CodeLine; no: number; mark?: SourceMark; lit: boolean }) {
  return (
    <div data-line={no} className={cx("grid grid-cols-[48px_3px_minmax(0,1fr)] gap-x-12 pr-24", lit && "bg-raised")}>
      <span aria-hidden className="text-right type-code-block text-faint select-none">
        {no}
      </span>
      <span title={mark && SAID[mark]} className={cx("select-none", mark && MARK[mark], mark === "del" && "h-4")} />
      <span className={cx(TEXT, "min-w-0 text-soft")}>
        {line.length === 0
          ? "\n"
          : line.map((token, i) =>
              token.tone ? (
                <span key={i} className={CODE_TONE_CLASS[token.tone]}>
                  {token.text}
                </span>
              ) : (
                token.text
              ),
            )}
      </span>
    </div>
  );
});

/**
 * A whole source file, edge to edge: line numbers, a thin bar beside the lines that changed, and the
 * colours of `CodeBlock`. Long lines wrap. It never scrolls itself, so its host's scroller keeps the place.
 */
export function SourceView({ code, tokens, marks, highlight, onChange, tabSize = 4, label, className, ...rest }: SourceViewProps) {
  const root = useRef<HTMLDivElement>(null);
  const source = code.split("\n");
  // The file's last newline ends its last line; it doesn't start another, except while typing there.
  if (!onChange && source.length > 1 && source[source.length - 1] === "") source.pop();
  const lines = source.map((text, i): CodeLine => tokens?.[i] ?? (text ? [{ text }] : []));
  const [from, to] = highlight ?? [0, 0];

  useEffect(() => {
    if (from) root.current?.querySelector(`[data-line="${from}"]`)?.scrollIntoView?.({ block: "center" });
  }, [from, to]);

  const keyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key !== "Tab" || e.shiftKey || e.altKey || e.ctrlKey || e.metaKey) return;
    e.preventDefault();
    // execCommand keeps the edit on the browser's undo stack; setRangeText is the fallback.
    if (document.execCommand?.("insertText", false, " ".repeat(tabSize))) return;
    const el = e.currentTarget;
    el.setRangeText(" ".repeat(tabSize), el.selectionStart, el.selectionEnd, "end");
    onChange?.(el.value);
  };

  return (
    <div ref={root} role="region" aria-label={label} className={cx("relative", className)} {...rest}>
      <div aria-hidden={onChange ? true : undefined} className={onChange && "pointer-events-none"}>
        {lines.map((line, i) => (
          <Line key={i} no={i + 1} line={line} mark={marks?.[i + 1]} lit={i + 1 >= from && i + 1 <= to} />
        ))}
      </div>
      {onChange && (
        <div className="absolute inset-0 grid grid-cols-[48px_3px_minmax(0,1fr)] gap-x-12 pr-24">
          <textarea
            aria-label={label}
            value={code}
            spellCheck={false}
            autoCapitalize="off"
            autoComplete="off"
            onChange={(e) => onChange(e.target.value)}
            onKeyDown={keyDown}
            className={cx(TEXT, "col-start-3 m-0 size-full resize-none overflow-hidden bg-transparent p-0 text-transparent caret-live outline-none selection:bg-live/25 selection:text-transparent")}
          />
        </div>
      )}
    </div>
  );
}
