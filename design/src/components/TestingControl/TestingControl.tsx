import type { HTMLAttributes } from "react";
import { cx } from "../../lib/cx";
import { Button } from "../Button/Button";

export type TestingControlProps = {
  /** "Testing v5", "Testing a change". */
  label: string;
  onStop: () => void;
} & HTMLAttributes<HTMLDivElement>;

/** A test run's state and its Stop, inside the floating button box of the page being tested. */
export function TestingControl({ label, onStop, className, ...rest }: TestingControlProps) {
  return (
    <div className={cx("flex items-center gap-8 border-r border-border-strong pr-6 pl-8", className)} {...rest}>
      <span aria-hidden className="size-8 shrink-0 rounded-pill bg-live" />
      <span role="status" className="type-ui whitespace-nowrap text-fg">
        {label}
      </span>
      <Button size="sm" onClick={onStop}>
        Stop
      </Button>
    </div>
  );
}
