import { useId, useState, type HTMLAttributes } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { Button } from "../Button/Button";

export type ReviewedCallProps = {
  /** The command, or the path. */
  target: string;
  /** `overruled`: turned back, and the person allowed it once after all. */
  outcome: "allowed" | "refused" | "overruled";
  reason: string;
  /** The person's own words that it rested on. */
  askedIn?: string;
  /** Lets through once what was turned back. */
  onAllow?: () => void;
  busy?: boolean;
  defaultOpen?: boolean;
} & HTMLAttributes<HTMLDivElement>;

const WORD = { allowed: "Reviewed", refused: "Turned back", overruled: "Allowed once" };

/** What a second model decided in the person's place, on one line; it opens to say why. */
export function ReviewedCall({ target, outcome, reason, askedIn, onAllow, busy, defaultOpen = false, className, ...rest }: ReviewedCallProps) {
  const [open, setOpen] = useState(defaultOpen);
  const body = useId();
  const refused = outcome === "refused";
  return (
    <div className={cx("flex flex-col", className)} {...rest}>
      <button type="button" aria-expanded={open} aria-controls={open ? body : undefined} onClick={() => setOpen(!open)} className="flex min-h-28 w-full items-center gap-10 rounded-xs text-left">
        <Icon name={refused ? "shield-x" : "shield-check"} size={14} className={cx("shrink-0", refused ? "text-retrying" : "text-muted")} />
        <span title={target} className="min-w-0 flex-1 truncate type-mono-sm text-soft">
          {target}
        </span>
        <span className={cx("shrink-0 type-small", refused ? "text-retrying" : "text-faint")}>{WORD[outcome]}</span>
        <Icon name={open ? "chevron-down" : "chevron-right"} size={13} tone="faint" className="shrink-0" />
      </button>
      {open && (
        <div id={body} className="flex flex-col items-start gap-8 pb-8 pl-24">
          <p className="type-small-para wrap-anywhere text-muted">{outcome === "overruled" ? "You allowed it once. It had been turned back: " : ""}{reason}</p>
          {askedIn && (
            <p className="type-small-para wrap-anywhere text-muted">
              You asked for this: <q className="text-fg">{askedIn}</q>
            </p>
          )}
          {refused && onAllow && (
            <Button size="sm" loading={busy} onClick={onAllow}>
              Allow once
            </Button>
          )}
        </div>
      )}
    </div>
  );
}
