import { useId, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

export type AbilityRowProps = {
  /** What it can do, in plain words: "Listen and speak". */
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  /** One line worth knowing once it is ticked: a download and its size, that it uses tokens, a warning. */
  note?: ReactNode;
  /** Its settings in a few words, beside it; pressing it shows the settings below. */
  summary?: string;
  /** Whether the settings below are shown. */
  expanded?: boolean;
  onExpandedChange?: (expanded: boolean) => void;
  /** The settings behind the summary. */
  children?: ReactNode;
  /** Shown as it is, without being changeable. */
  readOnly?: boolean;
  className?: string;
};

/**
 * One thing an agent can do: a tick, its name, a note once it is on, and the settings behind it.
 * Used in Guided, Custom and Config, so the same ability reads the same everywhere.
 */
export function AbilityRow({ label, checked, onChange, note, summary, expanded = false, onExpandedChange, children, readOnly, className }: AbilityRowProps) {
  const body = useId();
  const hasSettings = checked && !!children;
  return (
    <li className={cx("flex flex-col", className)}>
      <div className="flex items-center rounded-md hover:bg-surface">
        <button
          type="button"
          role="checkbox"
          aria-checked={checked}
          aria-readonly={readOnly || undefined}
          disabled={readOnly}
          onClick={() => onChange(!checked)}
          className="flex min-h-36 min-w-0 flex-1 items-start gap-12 rounded-md px-8 py-8 text-left focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-live disabled:cursor-default"
        >
          <span
            aria-hidden
            className={cx(
              "mt-2 inline-flex size-16 shrink-0 items-center justify-center rounded-xs border",
              checked ? "border-ink bg-ink text-ground" : "border-border-strong",
              readOnly && "opacity-60",
            )}
          >
            {checked && <Icon name="check" size={12} />}
          </span>
          <span className="flex min-w-0 flex-col gap-2">
            <span className="type-ui-medium text-fg">{label}</span>
            {checked && note && <span className="type-small text-muted">{note}</span>}
          </span>
        </button>
        {hasSettings && summary !== undefined && (
          <button
            type="button"
            aria-expanded={expanded}
            aria-controls={body}
            aria-label={`${label}: settings`}
            onClick={() => onExpandedChange?.(!expanded)}
            className="flex min-h-36 min-w-0 shrink items-center gap-6 rounded-md px-8 type-small text-faint hover:text-fg focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-live"
          >
            <span className="truncate">{summary}</span>
            <Icon name={expanded ? "chevron-down" : "chevron-right"} size={14} />
          </button>
        )}
      </div>
      {hasSettings && (summary === undefined || expanded) && (
        <div id={body} className="pt-4 pr-8 pb-14 pl-32">
          {children}
        </div>
      )}
    </li>
  );
}

/** A list of ability rows. */
export function AbilityList({ children, label, className }: { children: ReactNode; label: string; className?: string }) {
  return (
    <ul aria-label={label} className={cx("-mx-8 flex flex-col", className)}>
      {children}
    </ul>
  );
}

export type SelfManageFamily = "addon" | "channel" | "mcp";

const FAMILIES: { key: SelfManageFamily; label: string }[] = [
  { key: "addon", label: "Addons" },
  { key: "channel", label: "Channels" },
  { key: "mcp", label: "MCP servers" },
];

/** What self-management covers, in words: "All", or the kinds allowed. */
export function selfManageSummary(value: Record<SelfManageFamily, boolean>): string {
  const on = FAMILIES.filter((f) => value[f.key]);
  return on.length === FAMILIES.length ? "All" : on.map((f) => f.label).join(", ");
}

export type AbilitySubChoicesProps = {
  value: Record<SelfManageFamily, boolean>;
  onChange: (family: SelfManageFamily, on: boolean) => void;
  readOnly?: boolean;
};

/** The three kinds of connection an agent may change on its own, each one its own tick. */
export function AbilitySubChoices({ value, onChange, readOnly }: AbilitySubChoicesProps) {
  return (
    <div className="flex flex-col gap-8">
      <p className="max-w-[60ch] type-small text-muted">It can add, change and remove these itself, from a conversation.</p>
      <div role="group" aria-label="What it may change" className="-ml-8 flex flex-wrap gap-x-8">
        {FAMILIES.map((f) => (
          <button
            key={f.key}
            type="button"
            role="checkbox"
            aria-checked={value[f.key]}
            disabled={readOnly}
            onClick={() => onChange(f.key, !value[f.key])}
            className="flex min-h-36 items-center gap-10 rounded-md px-8 hover:bg-surface focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-live disabled:cursor-default"
          >
            <span
              aria-hidden
              className={cx(
                "inline-flex size-16 items-center justify-center rounded-xs border",
                value[f.key] ? "border-ink bg-ink text-ground" : "border-border-strong",
                readOnly && "opacity-60",
              )}
            >
              {value[f.key] && <Icon name="check" size={12} />}
            </span>
            <span className="type-ui-medium text-fg">{f.label}</span>
          </button>
        ))}
      </div>
      {value.mcp && <p className="max-w-[60ch] type-small text-muted">Local MCP servers run commands on the machine Vizier runs on.</p>}
    </div>
  );
}
