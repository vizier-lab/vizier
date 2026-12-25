import type { ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { EntryList } from "../EntryList/EntryList";
import { EntryRow } from "../EntryRow/EntryRow";
import { SettingsSection } from "../SettingsSection/SettingsSection";
import { Switch } from "../Switch/Switch";

/** A longer group is one row that opens its own list, so a step stays short whatever the agent has. */
export const PICK_LIMIT = 12;

export type PickItem = {
  id: string;
  name: string;
  /** The name is an identifier. */
  mono?: boolean;
  lead?: ReactNode;
  detail?: ReactNode;
  /** At the right, before the switch: when it runs. */
  fact?: ReactNode;
  /** It can't be included; `detail` says why. */
  blocked?: boolean;
};

export type PickSectionProps = {
  title: string;
  description?: ReactNode;
  /** What the items are called, for the one-row form: `["schedule", "schedules"]`. */
  noun: [one: string, many: string];
  items: PickItem[];
  picked: string[];
  onPick: (id: string, on: boolean) => void;
  /** Opens the full list. Without it, every row is drawn. */
  onOpenAll?: () => void;
  /** Before the one-row form's count. */
  lead?: ReactNode;
  /** Under the rows: what including something here means. */
  children?: ReactNode;
};

/** Things that can be included one by one, in an export or an import: a switch per row. */
export function PickSection({ title, description, noun, items, picked, onPick, onOpenAll, lead, children }: PickSectionProps) {
  if (items.length === 0) return null;
  const on = items.filter((item) => picked.includes(item.id));
  const folded = onOpenAll !== undefined && items.length > PICK_LIMIT;
  return (
    <SettingsSection title={title} description={description}>
      <EntryList aria-label={title}>
        {folded ? (
          <EntryRow
            lead={lead}
            name={`${items.length.toLocaleString("en-US")} ${noun[1]}`}
            detail={(on.length ? on : items).slice(0, 3).map((item) => item.name).join(", ")}
            fact={
              <span className="inline-flex items-center gap-12">
                {on.length === items.length ? "All included" : on.length === 0 ? "None included" : `${on.length.toLocaleString("en-US")} included`}
                <Icon name="chevron-right" size={14} />
              </span>
            }
            onSelect={onOpenAll}
          />
        ) : (
          items.map((item) => <PickRow key={item.id} item={item} on={picked.includes(item.id)} onPick={onPick} />)
        )}
      </EntryList>
      {children}
    </SettingsSection>
  );
}

/** One thing to include, as `PickSection` and the full list draw it. */
export function PickRow({ item, on, onPick }: { item: PickItem; on: boolean; onPick: (id: string, on: boolean) => void }) {
  return (
    <EntryRow
      lead={item.lead}
      name={item.name}
      mono={item.mono}
      detail={item.detail}
      fact={item.fact}
      off={!on || undefined}
      action={<Switch aria-label={item.name} checked={on && !item.blocked} disabled={item.blocked} onCheckedChange={(next) => onPick(item.id, next)} />}
    />
  );
}
