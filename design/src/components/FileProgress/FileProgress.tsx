import type { ReactNode } from "react";
import { ProgressBar } from "../ProgressBar/ProgressBar";

export type FileProgressProps = {
  name: string;
  state: "sending" | "checking" | "ready" | "failed";
  /** 0 to 100 while sending; left out when how much has gone can't be known. */
  value?: number;
  /** While sending: "38 MB of 91 MB", or the size alone. */
  amount?: string;
  /** Why it failed. */
  reason?: string;
  /** After a failure: try again, pick another. */
  children?: ReactNode;
};

const SAYS = { sending: "Sending the file…", checking: "Checking the file…", ready: "Ready" };

/** A file on its way to the server: how much has gone, then that it is being checked. */
export function FileProgress({ name, state, value, amount, reason, children }: FileProgressProps) {
  const failed = state === "failed";
  return (
    <div className="flex min-w-0 flex-col gap-14">
      <ProgressBar
        label={name}
        value={state === "sending" ? value : undefined}
        state={failed ? "failed" : state === "ready" ? "done" : "running"}
        detail={failed ? undefined : state === "sending" ? (amount ?? SAYS.sending) : SAYS[state]}
      />
      {/* Said once per stage: a reader isn't told every percentage. */}
      <span role="status" className="sr-only">
        {failed ? "" : SAYS[state]}
      </span>
      {failed && (
        <p role="alert" className="type-small text-failed-text">
          {reason}
        </p>
      )}
      {children && <div className="flex flex-wrap gap-8">{children}</div>}
    </div>
  );
}
