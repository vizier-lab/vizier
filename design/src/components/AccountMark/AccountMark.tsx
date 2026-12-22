import type { HTMLAttributes, ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

export type AccountKind = "local" | "server";

/** What an account row says about an account that isn't simply ready. */
export type AccountProblem = "signed_out" | "unreachable" | "incompatible" | "certificate_changed" | "unavailable";

export type AccountMarkProps = {
  kind: AccountKind;
  /** The account's name; a server shows its initial. */
  label: string;
  /** 32 in menus, 28 in settings rows. */
  size?: 32 | 28;
  /** The dashed "Set up This computer" mark. */
  dashed?: boolean;
} & HTMLAttributes<HTMLSpanElement>;

/** Which place an account is: a computer for This computer, the server's initial otherwise. */
export function AccountMark({ kind, label, size = 32, dashed, className, ...rest }: AccountMarkProps) {
  return (
    <span
      aria-hidden
      className={cx(
        "grid shrink-0 place-items-center type-ui-strong",
        size === 32 ? "size-32 rounded-md" : "size-28 rounded-sm",
        dashed ? "border border-dashed border-border-hover text-muted" : "border border-border bg-surface text-soft",
        className,
      )}
      {...rest}
    >
      {kind === "local" ? <Icon name="monitor" size={size === 32 ? 16 : 14} /> : label.replace(/^\[/, "").charAt(0).toUpperCase() || "?"}
    </span>
  );
}

/** The small server initial on the rail avatar, so the active server shows without opening the menu. */
export function AccountBadge({ label, className }: { label: string; className?: string }) {
  return (
    <span
      aria-hidden
      className={cx(
        "absolute -right-5 -bottom-5 grid size-16 place-items-center rounded-xs bg-fg type-mono-xs-medium text-ground ring-2 ring-shell",
        className,
      )}
    >
      {label.replace(/^\[/, "").charAt(0).toUpperCase()}
    </span>
  );
}

const PROBLEMS: Record<AccountProblem, { text: string; tone: "wait" | "bad" }> = {
  signed_out: { text: "Signed out", tone: "wait" },
  unreachable: { text: "Unreachable", tone: "bad" },
  incompatible: { text: "Needs update", tone: "bad" },
  certificate_changed: { text: "Certificate changed", tone: "bad" },
  unavailable: { text: "Unavailable", tone: "bad" },
};

/** Only problems get colour: amber for something the person does, ember for something wrong. */
export function AccountProblemTag({ problem }: { problem: AccountProblem }) {
  const p = PROBLEMS[problem];
  return (
    <span className={cx("inline-flex shrink-0 items-center gap-6 type-small whitespace-nowrap", p.tone === "wait" ? "text-retrying" : "text-failed-text")}>
      <span aria-hidden className={cx("size-7 rounded-pill", p.tone === "wait" ? "bg-retrying" : "bg-failed")} />
      {p.text}
    </span>
  );
}

export type AccountRowProps = {
  kind: AccountKind;
  label: string;
  /** Under the name: "Runs on this machine", or `user@host` (shown in mono). */
  sub?: ReactNode;
  /** Mono `sub`, for an identifier. */
  monoSub?: boolean;
  active?: boolean;
  problem?: AccountProblem;
  dashed?: boolean;
  /** Bigger touch targets in the phone sheet. */
  roomy?: boolean;
} & Omit<HTMLAttributes<HTMLButtonElement>, "role">;

/** One account in the account menu: a radio item that switches to it. */
export function AccountRow({ kind, label, sub, monoSub, active, problem, dashed, roomy, className, ...rest }: AccountRowProps) {
  return (
    <button
      type="button"
      role={dashed ? "menuitem" : "menuitemradio"}
      aria-checked={dashed ? undefined : !!active}
      className={cx(
        "flex w-full items-center gap-10 rounded-sm px-8 py-6 text-left transition-colors hover:bg-raised focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-live",
        roomy ? "min-h-56" : "min-h-46",
        active && "bg-raised hover:bg-pressed",
        className,
      )}
      {...rest}
    >
      <AccountMark kind={kind} label={label} dashed={dashed} />
      <span className="flex min-w-0 flex-1 flex-col gap-2">
        <span className={cx("truncate type-ui-medium", dashed ? "text-soft" : "text-fg")}>{label}</span>
        {sub && <span className={cx("truncate text-faint", monoSub ? "type-mono-xs" : "type-small")}>{sub}</span>}
      </span>
      {active ? <Icon name="check" size={15} /> : problem ? <AccountProblemTag problem={problem} /> : null}
    </button>
  );
}
