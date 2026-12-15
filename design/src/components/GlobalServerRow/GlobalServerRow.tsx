import type { HTMLAttributes, ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { Status } from "../Status/Status";
import type { ServerRowProps } from "../ServerRow/ServerRow";
import { Switch } from "../Switch/Switch";

export type GlobalServerRowProps = {
  name: string;
  description?: ReactNode;
  state: ServerRowProps["state"];
  /** In place of the state's own words: "Not connected", "Name already in use". */
  stateLabel?: ReactNode;
  /** Why it is down. */
  detail?: ReactNode;
  /** Tool count while connected. */
  tools?: number;
  connected: boolean;
  onConnectedChange: (connected: boolean) => void;
  disabled?: boolean;
  /** In place of the switch once it is turned off: disconnecting, or nothing. */
  action?: ReactNode;
} & HTMLAttributes<HTMLDivElement>;

/**
 * A server the whole install shares, on one agent's page (X109): what it is for, how it is, and a
 * switch to connect it. It never says where the server is. On a phone the state goes under the name.
 */
export function GlobalServerRow({ name, description, state, stateLabel, detail, tools, connected, onConnectedChange, disabled, action, className, ...rest }: GlobalServerRowProps) {
  const off = state === "turned-off";
  return (
    <div className={cx("flex min-h-56 items-center gap-14 px-16 py-12", className)} {...rest}>
      <span className="grid size-28 shrink-0 place-items-center rounded-md bg-raised">
        <Icon name="mcp" size={15} tone="muted" />
      </span>
      <div className="flex min-w-0 flex-1 flex-col gap-x-14 gap-y-6 sm:flex-row sm:items-center">
        <div className="flex min-w-0 flex-1 flex-col gap-2">
          <span className={cx("type-code-medium wrap-anywhere", off ? "text-muted" : "text-fg")}>{name}</span>
          {description != null && <span className="type-small-para text-muted wrap-anywhere">{description}</span>}
        </div>
        <div className="flex min-w-0 flex-col gap-2 sm:w-160 sm:shrink-0">
          <Status state={state} label={stateLabel} font="sans" />
          {(detail || tools != null) && <span className="type-small text-faint wrap-anywhere">{detail ?? `${tools} ${tools === 1 ? "tool" : "tools"}`}</span>}
        </div>
      </div>
      <span className="flex w-32 shrink-0 justify-end">
        {action ?? <Switch checked={connected} onCheckedChange={onConnectedChange} disabled={disabled} aria-label={`Connect ${name}`} />}
      </span>
    </div>
  );
}
