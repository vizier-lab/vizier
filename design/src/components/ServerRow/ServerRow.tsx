import type { ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { Status, type StatusState } from "../Status/Status";
import { Switch } from "../Switch/Switch";
import { TableRow, type TableRowProps } from "../TableRow/TableRow";

export type ServerRowProps = {
  name: string;
  transport: "remote" | "local";
  /** URL or command line. */
  target: string;
  state: Extract<StatusState, "connected" | "reconnecting" | "disabled" | "failed" | "turned-off">;
  /** In place of the state's own words, such as a link to where it was turned off. */
  stateLabel?: ReactNode;
  /** "timed out listing tools · retry in 20s". */
  detail?: ReactNode;
  /** The category its tools appear under (`<key>_mcp` when the key is taken). Left out, its column is too. */
  category?: string;
  tools?: number;
  enabled: boolean;
  onEnabledChange: (enabled: boolean) => void;
  /** In place of the switch: the one thing left to do, such as removing it. */
  action?: ReactNode;
} & Omit<TableRowProps, "cells">;

/** An MCP server in the servers table (X62). Columns: server, status, category, tools, on. */
export function ServerRow({ name, transport, target, state, stateLabel, detail, category, tools, enabled, onEnabledChange, action, ...rest }: ServerRowProps) {
  return (
    <TableRow
      cells={[
        <div className="flex items-start gap-10">
          <Icon
            name={transport === "remote" ? "globe" : "square-terminal"}
            size={15}
            tone="muted"
            title={transport === "remote" ? "remote" : "local command"}
            className="mt-2"
          />
          <div className="flex min-w-0 flex-col gap-2">
            <span className="type-code-medium text-fg">{name}</span>
            <span className="type-mono-xs break-all text-faint">{target}</span>
          </div>
        </div>,
        <div className="flex min-w-0 flex-col gap-2">
          <Status state={state} label={stateLabel} font="sans" className="max-w-full [&>span:last-child]:whitespace-normal" />
          {detail && (
            <span className="type-small line-clamp-3 text-faint [overflow-wrap:anywhere]" title={typeof detail === "string" ? detail : undefined}>
              {detail}
            </span>
          )}
        </div>,
        ...(category === undefined ? [] : [<span className="type-mono-sm text-muted">{category}</span>]),
        <span className="type-mono-sm text-muted">{tools ?? "–"}</span>,
        action ?? <Switch checked={enabled} onCheckedChange={onEnabledChange} aria-label={`${name} enabled`} />,
      ]}
      {...rest}
    />
  );
}
