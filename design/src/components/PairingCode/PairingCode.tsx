import type { HTMLAttributes, ReactNode } from "react";
import { cx } from "../../lib/cx";

export type PairingCodeProps = {
  /** The code to type on the phone; absent while one is being asked for. */
  code?: string;
  /** Above the code: what to do with it. */
  instruction: ReactNode;
  /** Under the code: where on the phone to enter it. */
  steps: ReactNode;
  /** "Expires in 2:41". */
  expiry?: ReactNode;
} & HTMLAttributes<HTMLDivElement>;

/** A code that links an account to a connection, large enough to copy from across a desk. */
export function PairingCode({ code, instruction, steps, expiry, className, ...rest }: PairingCodeProps) {
  return (
    <div role="status" className={cx("flex flex-col gap-8 rounded-lg border border-border bg-ground px-20 py-16", className)} {...rest}>
      <p className="type-small-para text-muted">{instruction}</p>
      {code ? (
        <p className="type-display font-mono tracking-widest break-all text-fg select-all">{code}</p>
      ) : (
        <p className="type-mono-sm text-faint">Asking for a code…</p>
      )}
      <p className="type-small-para text-muted">{steps}</p>
      {expiry && <p className="type-mono-xs text-faint">{expiry}</p>}
    </div>
  );
}
