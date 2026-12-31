import type { HTMLAttributes, ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import type { IconName } from "../../icons/map";
import { cx } from "../../lib/cx";
import { CopyText } from "../CodeBlock/CopyText";

/** `met` and `missing` are for what it needs; the rest is only named. */
export type PluginFactState = "met" | "missing" | "unknown";

export type PluginFactProps = {
  icon?: IconName;
  state?: PluginFactState;
  name: ReactNode;
  /** What it means, in full: a review is read, so nothing is cut. */
  detail?: ReactNode;
  /** One word at the right: "Found", "Missing", "New". */
  fact?: ReactNode;
  tone?: "failed" | "waiting";
  /** A command for the person to run themselves. Vizier never runs it. */
  command?: string;
  action?: ReactNode;
} & Omit<HTMLAttributes<HTMLLIElement>, "children">;

const STATES: Record<PluginFactState, { icon: IconName; className: string }> = {
  met: { icon: "check", className: "text-live-text" },
  missing: { icon: "close", className: "text-failed-text" },
  unknown: { icon: "info", className: "text-faint" },
};

/** Something a plugin may do, adds or needs (X142), said in whole sentences. Goes in a `PluginFacts`. */
export function PluginFact({ icon, state, name, detail, fact, tone, command, action, className, ...rest }: PluginFactProps) {
  const mark = state ? STATES[state] : { icon: icon ?? "info", className: "text-muted" };
  return (
    <li className={cx("grid grid-cols-[1rem_minmax(0,1fr)_auto] items-start gap-x-12 gap-y-8 py-8", className)} {...rest}>
      <span aria-hidden className={cx("flex h-20 items-center", mark.className)}>
        <Icon name={mark.icon} size={15} />
      </span>
      <span className="flex min-w-0 flex-col gap-2">
        <span className="type-ui-medium text-fg wrap-anywhere">{name}</span>
        {detail != null && <span className="type-small-para text-muted wrap-anywhere">{detail}</span>}
      </span>
      <span className="flex min-h-20 items-center gap-8">
        {fact != null && <span className={cx("type-small whitespace-nowrap", tone === "failed" ? "text-failed-text" : tone === "waiting" ? "text-retrying" : "text-faint")}>{fact}</span>}
        {action}
      </span>
      {command && (
        <span className="col-start-2 col-end-4 flex min-w-0 items-center gap-12 rounded-md bg-surface px-12 py-8">
          <code className="min-w-0 flex-1 type-code text-soft wrap-anywhere">{command}</code>
          <CopyText text={command} />
        </span>
      )}
    </li>
  );
}

/** PluginFacts under one another. */
export function PluginFacts({ className, ...rest }: HTMLAttributes<HTMLUListElement>) {
  return <ul className={cx("-my-8 flex flex-col", className)} {...rest} />;
}
