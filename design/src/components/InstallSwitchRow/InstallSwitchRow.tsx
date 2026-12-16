import { useId, type ButtonHTMLAttributes, type HTMLAttributes, type ReactNode } from "react";
import { cx } from "../../lib/cx";
import { integrationBrands } from "../IntegrationLogo/brands";
import { IntegrationLogo } from "../IntegrationLogo/IntegrationLogo";
import { Switch } from "../Switch/Switch";

export type InstallSwitchRowProps = {
  /** Integration kind id, for its logo. One without a logo shows its first letter. */
  kind?: string;
  /** In place of the logo; null for a row with nothing in front. */
  leading?: ReactNode;
  name: string;
  description?: ReactNode;
  /** Who uses it: "3 agents", "Not in use". */
  usage?: ReactNode;
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
  /** What the switch does, when "<name> allowed" is not it. */
  switchLabel?: string;
  /** A change is being saved: the switch waits. */
  busy?: boolean;
  /** Makes the name and description a button, for something that can be edited. */
  onOpen?: () => void;
  openProps?: ButtonHTMLAttributes<HTMLButtonElement> & { [data: `data-${string}`]: string };
  /** Open beside the list. */
  selected?: boolean;
} & Omit<HTMLAttributes<HTMLDivElement>, "children">;

/**
 * Something the whole install can have on or off (X107). Its own grid rather than a ListItem,
 * because on a phone who uses it moves under the name.
 */
export function InstallSwitchRow({ kind, leading, name, description, usage, checked, onCheckedChange, switchLabel, busy, onOpen, openProps, selected, className, ...rest }: InstallSwitchRowProps) {
  const id = useId();
  const front = leading !== undefined ? leading : <KindTile kind={kind} name={name} />;
  const words = (
    <>
      <span className={cx("type-body-strong wrap-anywhere transition-colors", checked ? "text-fg" : "text-muted", onOpen && "group-hover/open:underline underline-offset-3")}>{name}</span>
      {description != null && (
        <span id={id} className="type-small-para text-muted wrap-anywhere">
          {description}
        </span>
      )}
    </>
  );
  return (
    <div
      className={cx(
        "grid items-center gap-x-14 gap-y-2 rounded-md px-16 py-10 transition-colors hover:bg-surface",
        front == null
          ? "grid-cols-[minmax(0,1fr)_auto_2rem] max-sm:grid-cols-[minmax(0,1fr)_2rem]"
          : "grid-cols-[1.75rem_minmax(0,1fr)_auto_2rem] max-sm:grid-cols-[1.75rem_minmax(0,1fr)_2rem]",
        selected && "bg-surface",
        className,
      )}
      {...rest}
    >
      {front != null && <span className={cx("flex transition-opacity", !checked && "opacity-50 grayscale")}>{front}</span>}
      {onOpen ? (
        <button type="button" onClick={onOpen} aria-label={`Edit ${name}`} aria-describedby={description != null ? id : undefined} className="group/open flex min-w-0 flex-col gap-2 rounded-xs text-left" {...openProps}>
          {words}
        </button>
      ) : (
        <span className="flex min-w-0 flex-col gap-2">{words}</span>
      )}
      <span className={cx("type-ui whitespace-nowrap text-muted max-sm:row-start-2 max-sm:justify-self-start", front == null ? "max-sm:col-start-1" : "max-sm:col-start-2")}>{usage}</span>
      <Switch
        checked={checked}
        onCheckedChange={onCheckedChange}
        disabled={busy}
        aria-busy={busy || undefined}
        aria-label={switchLabel ?? `${name} allowed`}
        aria-describedby={description != null ? id : undefined}
        // The track is 18px high; a finger needs more.
        className={cx("relative after:absolute after:-inset-x-6 after:-inset-y-12 max-sm:row-start-1", front == null ? "max-sm:col-start-2" : "max-sm:col-start-3")}
      />
    </div>
  );
}

function KindTile({ kind, name }: { kind?: string; name: string }) {
  if (kind && integrationBrands[kind]) return <IntegrationLogo kind={kind} size={28} aria-hidden />;
  return (
    <span aria-hidden className="grid size-28 place-items-center rounded-md bg-raised type-ui-medium text-soft">
      {name.slice(0, 1).toUpperCase()}
    </span>
  );
}
