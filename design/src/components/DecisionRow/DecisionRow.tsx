import { Fragment, useId, type HTMLAttributes, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { MockupIcon, mockupWords, type MockupState } from "../MockupCard/MockupCard";

/** Answered as a mockup is. Failed: it was approved, and its check then showed it is wrong. */
export type DecisionState = Exclude<MockupState, "missing"> | "failed";

export const decisionWords = (state: DecisionState) => (state === "failed" ? "Didn’t hold" : mockupWords(state));

export function DecisionIcon({ state, className }: { state: DecisionState; className?: string }) {
  return state === "failed" ? <Icon name="circle-x" size={14} className={cx("shrink-0 text-failed-text", className)} /> : <MockupIcon state={state} className={className} />;
}

const TEXT: Record<DecisionState, string> = { approved: "text-faint", asked: "text-faint", waiting: "text-retrying", failed: "text-failed-text" };

export type DecisionOption = { name: string; good?: ReactNode; bad?: ReactNode; chosen: boolean };

export type DecisionRowProps = {
  /** "AD1". */
  id: string;
  title: ReactNode;
  state: DecisionState;
  /** Instead of the state's words: "Approved 31 Dec". */
  note?: string;
  options: DecisionOption[];
  /** Asks for another option. Without it none can be chosen. */
  onChoose?: (name: string) => void;
  /** Why, what it costs, what would show it is wrong. The ones without words are left out. */
  facts: { label: string; text: ReactNode }[];
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** What else is written about it. */
  children?: ReactNode;
  /** The person's answer. */
  action?: ReactNode;
} & Omit<HTMLAttributes<HTMLDivElement>, "id" | "title">;

/** One decision a plan rests on. Opened, it shows what else was possible and what it costs. */
export function DecisionRow({ id, title, state, note, options, onChoose, facts, open, onOpenChange, children, action, className, ...rest }: DecisionRowProps) {
  const body = useId();
  return (
    <div data-requirement={id} className={cx("-mx-8 scroll-mt-8 rounded-md", className)} {...rest}>
      <button
        type="button"
        aria-expanded={open}
        aria-controls={open ? body : undefined}
        onClick={() => onOpenChange(!open)}
        className="grid w-full grid-cols-[14px_32px_minmax(0,1fr)_auto] items-baseline gap-x-10 rounded-md p-8 text-left transition-colors hover:bg-surface"
      >
        <DecisionIcon state={state} className="self-center" />
        <span className="type-mono-sm text-faint">{id}</span>
        <span className="type-ui-medium text-fg">{title}</span>
        <span className={cx("type-mono-xs", TEXT[state])}>{note ?? decisionWords(state)}</span>
      </button>
      {open && (
        <div id={body} className="px-8 pt-4 pb-16 sm:grid sm:grid-cols-[14px_32px_minmax(0,1fr)] sm:gap-x-10">
          <div className="flex min-w-0 flex-col gap-14 sm:col-start-3">
            {options.length > 0 && (
              <ul aria-label="Options" className="flex flex-col border-t border-border">
                {options.map((o) => (
                  <li key={o.name} className="grid gap-x-16 gap-y-4 border-b border-border py-10 sm:grid-cols-[minmax(0,1fr)_minmax(0,2fr)]">
                    <div className="flex flex-col items-start gap-2">
                      <span className={cx("type-ui-para", o.chosen ? "text-fg" : "text-muted")}>{o.name}</span>
                      {o.chosen && <span className="type-mono-xs text-faint">Chosen</span>}
                      {!o.chosen && onChoose && (
                        <button type="button" aria-label={`Choose “${o.name}”`} onClick={() => onChoose(o.name)} className="rounded-xs type-small text-faint underline underline-offset-2 hover:text-fg">
                          Choose this
                        </button>
                      )}
                    </div>
                    <dl className="m-0 grid grid-cols-[12px_minmax(0,1fr)] content-start gap-x-8 gap-y-2 type-ui-para text-muted">
                      {([["+", "Good", o.good], ["−", "Bad", o.bad]] as const).map(
                        ([sign, label, text]) =>
                          text && (
                            <Fragment key={label}>
                              <dt className="text-faint">
                                <span aria-hidden>{sign}</span>
                                <span className="sr-only">{label}</span>
                              </dt>
                              <dd className="m-0">{text}</dd>
                            </Fragment>
                          ),
                      )}
                    </dl>
                  </li>
                ))}
              </ul>
            )}
            <dl className="m-0 grid grid-cols-[72px_minmax(0,1fr)] items-baseline gap-x-12 gap-y-6">
              {facts.map(
                ({ label, text }) =>
                  text && (
                    <Fragment key={label}>
                      <dt className="type-small-para text-faint">{label}</dt>
                      <dd className="m-0 type-ui-para text-soft">{text}</dd>
                    </Fragment>
                  ),
              )}
            </dl>
            {children}
            {action}
          </div>
        </div>
      )}
    </div>
  );
}
