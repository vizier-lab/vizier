import type { HTMLAttributes, InputHTMLAttributes, ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { Button } from "../Button/Button";

export type QuestionSetCardProps = {
  /** The set's title, at heading size. */
  title?: string;
  description?: string;
  /** A problem with the whole set, not one question (the server refused it without naming one). */
  error?: ReactNode;
  submitLabel?: string;
  dismissLabel?: string;
  onSubmit: () => void;
  onDismiss: () => void;
  /** Faint, at the end of the footer: what is still unanswered, "1 left". */
  remaining?: ReactNode;
  /** Without its frame and title, inside something that has them. */
  bare?: boolean;
  children: ReactNode;
} & Omit<HTMLAttributes<HTMLDivElement>, "title">;

/**
 * An agent's open questions, in the chat: a bordered card like the chat's other cards, its
 * questions one under another, and a short footer.
 */
export function QuestionSetCard({
  title,
  description,
  error,
  submitLabel = "Submit",
  dismissLabel = "Dismiss",
  onSubmit,
  onDismiss,
  remaining,
  bare,
  children,
  className,
  ...rest
}: QuestionSetCardProps) {
  return (
    <div
      role="group"
      aria-label={title ?? "Questions from the agent"}
      className={cx("flex flex-col", bare ? "gap-12" : "max-w-540 gap-20 rounded-lg border border-border bg-panel p-16", className)}
      {...rest}
    >
      {((title && !bare) || description) && (
        <div className="flex flex-col gap-2">
          {title && !bare && <h3 className="type-heading text-fg">{title}</h3>}
          {description && <p className="type-ui-para text-muted">{description}</p>}
        </div>
      )}
      {children}
      {error && <QuestionError>{error}</QuestionError>}
      <div className="flex items-center gap-8">
        <Button variant="primary" onClick={onSubmit}>
          {submitLabel}
        </Button>
        <Button variant="ghost" onClick={onDismiss}>
          {dismissLabel}
        </Button>
        {remaining && <span className="ml-auto type-mono-xs text-faint">{remaining}</span>}
      </div>
    </div>
  );
}

export type QuestionFieldProps = {
  prompt: ReactNode;
  /** The id of the field the prompt labels, for a text question. */
  htmlFor?: string;
  optional?: boolean;
  help?: ReactNode;
  error?: ReactNode;
  children: ReactNode;
} & HTMLAttributes<HTMLDivElement>;

/** One question: its prompt, its help, its answer, and what is wrong with it. */
export function QuestionField({ prompt, htmlFor, optional, help, error, children, className, ...rest }: QuestionFieldProps) {
  const Prompt = htmlFor ? "label" : "span";
  return (
    <div className={cx("flex flex-col gap-8", className)} {...rest}>
      <div className="flex flex-col gap-2">
        <Prompt htmlFor={htmlFor} className="type-body-medium text-fg">
          {prompt}
          {optional && <span className="type-body text-faint"> Optional</span>}
        </Prompt>
        {help && <p className="type-small text-faint">{help}</p>}
      </div>
      {children}
      {error && <QuestionError>{error}</QuestionError>}
    </div>
  );
}

function QuestionError({ children }: { children: ReactNode }) {
  return (
    <p role="alert" className="flex items-center gap-6 type-small text-failed-text">
      <Icon name="alert" size={13} />
      {children}
    </p>
  );
}

/** The choices of one question, one under another, or side by side for a pair (Yes / No). */
export function ChoiceRows({ pair, className, ...rest }: { pair?: boolean } & HTMLAttributes<HTMLDivElement>) {
  return <div className={cx("flex gap-6", pair ? "flex-row *:flex-1" : "flex-col", className)} {...rest} />;
}

export type ChoiceRowProps = {
  /** One of several (`radio`) or any number (`check`). */
  kind: "radio" | "check";
  label: ReactNode;
  /** Faint, at the end of the row. */
  description?: ReactNode;
} & Omit<InputHTMLAttributes<HTMLInputElement>, "type">;

/** A choice as a full-width row: the whole row is the target, and the chosen one is filled. */
export function ChoiceRow({ kind, label, description, disabled, className, ...rest }: ChoiceRowProps) {
  return (
    <label
      className={cx(
        "flex min-h-36 cursor-pointer items-center gap-10 rounded-md border border-border px-12 py-8 type-ui text-fg transition-colors",
        "hover:border-border-strong has-checked:border-border-hover has-checked:bg-surface",
        "has-focus-visible:outline has-focus-visible:outline-live",
        disabled && "cursor-not-allowed opacity-40",
        className,
      )}
    >
      <span className="relative inline-flex size-16 shrink-0">
        <input
          type={kind === "radio" ? "radio" : "checkbox"}
          disabled={disabled}
          className={cx(
            "peer size-16 appearance-none border border-border-strong well shadow-well outline-none checked:shadow-none",
            kind === "radio" ? "rounded-pill checked:border-ink" : "rounded-xs checked:border-ink checked:bg-ink",
          )}
          {...rest}
        />
        {kind === "radio" ? (
          <span aria-hidden className="pointer-events-none absolute top-4 left-4 hidden size-8 rounded-pill bg-ink peer-checked:block peer-checked:animate-pop-in motion-reduce:animate-none" />
        ) : (
          <Icon
            name="check"
            size={12}
            tone="inverse"
            className="pointer-events-none absolute top-2 left-2 hidden peer-checked:block peer-checked:animate-pop-in motion-reduce:animate-none"
          />
        )}
      </span>
      <span className="min-w-0 flex-1">{label}</span>
      {description && <span className="shrink-0 type-small text-faint">{description}</span>}
    </label>
  );
}

export type AnsweredQuestionsProps = {
  title?: string;
  /** Who answered: "Answered by alice". */
  byline: ReactNode;
  /** Each question with its answer; `null` for one left unanswered. */
  rows: { key: string; prompt: ReactNode; answer: ReactNode | null }[];
} & Omit<HTMLAttributes<HTMLDivElement>, "title">;

/** A set once answered: a short record of what was asked and what was given. */
export function AnsweredQuestions({ title, byline, rows, className, ...rest }: AnsweredQuestionsProps) {
  return (
    <div
      role="group"
      aria-label={title ?? "Answered questions"}
      className={cx("flex max-w-540 flex-col gap-10 rounded-lg border border-border px-14 py-12", className)}
      {...rest}
    >
      <div className="flex items-center gap-8">
        <Icon name="check" size={14} tone="faint" />
        {title && <span className="min-w-0 truncate type-ui-strong text-fg">{title}</span>}
        <span className="ml-auto shrink-0 type-small text-faint">{byline}</span>
      </div>
      <dl className="m-0 grid grid-cols-[minmax(0,1fr)_minmax(0,1.2fr)] gap-x-16 gap-y-6 type-ui-para">
        {rows.map((r) => (
          <div key={r.key} className="contents">
            <dt className="text-muted">{r.prompt}</dt>
            <dd className={cx("m-0 break-words", r.answer == null ? "text-faint" : "text-fg")}>{r.answer ?? "No answer"}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}

export type ClosedQuestionsProps = {
  title: string;
  /** Dismissed by the person, or withdrawn by the agent. */
  state: "dismissed" | "withdrawn";
  /** Faint, at the end: who dismissed it. */
  byline?: ReactNode;
} & Omit<HTMLAttributes<HTMLDivElement>, "title">;

/** A set nobody answered, as one quiet line. */
export function ClosedQuestions({ title, state, byline, className, ...rest }: ClosedQuestionsProps) {
  return (
    <div
      role="group"
      aria-label={title}
      className={cx("flex min-w-0 items-center gap-6 type-small text-faint", className)}
      {...rest}
    >
      <Icon name={state === "dismissed" ? "ban" : "undo"} size={13} tone="faint" className="shrink-0" />
      {/* A long title is cut before the word that says what became of it. */}
      <span className="min-w-0 truncate text-muted">{title}</span>
      <span className="shrink-0">· {state === "dismissed" ? "dismissed" : "withdrawn"}</span>
      {byline && <span className="shrink-0">· {byline}</span>}
    </div>
  );
}
