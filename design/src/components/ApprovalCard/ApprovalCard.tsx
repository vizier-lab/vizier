import type { HTMLAttributes, ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { Button } from "../Button/Button";

export type ApprovalAnswer = "once" | "always" | "deny";

export type ApprovalBodyProps = {
  /** Exactly what would happen: the command, or the path. */
  target: string;
  /** What the agent says it is for, in its own words. */
  intent?: string;
  /** Which rule asked, in words: "Commands ask under balanced". */
  reason: ReactNode;
  /** The rule that Always allow writes: "shell:cargo *", or "exact:" and the whole line. Left out where no rule can help. */
  rule?: string;
  onAnswer: (answer: ApprovalAnswer) => void;
  /** An answer is on its way. */
  busy?: ApprovalAnswer;
  /** In a dock over the page: the reason stands beside the answers, to take less height. */
  docked?: boolean;
};

export type ApprovalCardProps = {
  /** What it wants to do, in a few words: "Run a command". */
  title: ReactNode;
} & Omit<ApprovalBodyProps, "docked"> &
  Omit<HTMLAttributes<HTMLDivElement>, "title">;

/** What Always allow covers. A whole line stands above the button already, so it is not said again. */
function Always({ rule }: { rule: string }) {
  if (rule.startsWith("exact:")) return <>Always allow this exact command</>;
  return (
    <>
      Always allow <span className="type-code">{rule.replace(/^(shell|always):/, "")}</span>
    </>
  );
}

/** What would happen, why it asks, and the answers, for a card or a dock that has its title. */
export function ApprovalBody({ target, intent, reason, rule, onAnswer, busy, docked }: ApprovalBodyProps) {
  const button = (answer: ApprovalAnswer) => ({ size: "sm" as const, loading: busy === answer, disabled: !!busy, onClick: () => onAnswer(answer) });
  return (
    <div className={cx("flex flex-col", docked ? "gap-8" : "gap-12")}>
      {intent && (
        <p className="type-body-para wrap-anywhere text-fg">
          <span className="sr-only">The agent says: </span>
          {intent}
        </p>
      )}
      <pre className={cx("m-0 overflow-y-auto rounded-md well px-12 py-8 type-code whitespace-pre-wrap wrap-anywhere text-fg shadow-well", docked ? "max-h-96" : "max-h-160")}>{target}</pre>
      <div className="flex flex-wrap items-center justify-end gap-x-8 gap-y-12">
        <p className={cx("type-small-para text-muted", docked ? "min-w-160 flex-1" : "basis-full")}>{reason}</p>
        <div className="flex flex-wrap justify-end gap-8">
          <Button {...button("deny")}>Don’t allow</Button>
          {rule && (
            <Button {...button("always")}>
              <Always rule={rule} />
            </Button>
          )}
          <Button variant="primary" {...button("once")}>
            Allow once
          </Button>
        </div>
      </div>
    </div>
  );
}

/** The agent waits for the person before it does something in their project. */
export function ApprovalCard({ title, target, intent, reason, rule, onAnswer, busy, className, ...rest }: ApprovalCardProps) {
  return (
    <div role="group" aria-label="Permission needed" className={cx("flex flex-col gap-12 rounded-xl border border-border-strong bg-panel p-16", className)} {...rest}>
      <div className="flex items-center gap-8">
        <Icon name="shield-question" size={16} className="text-retrying" />
        <h3 className="min-w-0 flex-1 type-heading text-fg">{title}</h3>
      </div>
      <ApprovalBody target={target} intent={intent} reason={reason} rule={rule} onAnswer={onAnswer} busy={busy} />
    </div>
  );
}
