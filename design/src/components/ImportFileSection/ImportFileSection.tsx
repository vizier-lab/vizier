import type { ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import type { IconName } from "../../icons/map";
import { EntryList } from "../EntryList/EntryList";
import { EntryRow } from "../EntryRow/EntryRow";
import { Notice } from "../Notice/Notice";
import { SettingsSection } from "../SettingsSection/SettingsSection";
import { Switch } from "../Switch/Switch";

export type ImportPart = "memories" | "journal" | "artifacts" | "history";

export type ImportFileSectionProps = {
  /** The scroll target. */
  id?: string;
  agentName: string;
  /** The file's facts in one line: its name and size, the Vizier that wrote it, when. */
  facts: ReactNode;
  /** The newer Vizier that wrote the file, and what this one leaves out. */
  newer?: { version: string; current?: string };
  /** What the file holds of each part. Empty for a Vizierfile alone. */
  parts: Partial<Record<ImportPart, { count: number; bytes: number }>>;
  chosen: ImportPart[];
  onChosen: (parts: ImportPart[]) => void;
  /** For a Vizierfile alone: what the agent comes with, after "starts fresh with". */
  freshWith?: ReactNode;
};

const ROWS: { part: ImportPart; name: string; icon: IconName; detail: (n: number, bytes: number, agent: string) => string }[] = [
  { part: "memories", name: "Memories", icon: "memory", detail: (n, _, agent) => `${plural(n, "document")}, including who ${agent} is` },
  { part: "journal", name: "Learning journal", icon: "notebook-pen", detail: (n) => plural(n, "entry", "entries") },
  { part: "artifacts", name: "Artifacts", icon: "folder", detail: (n, bytes) => `${plural(n, "file")}, ${size(bytes)}` },
  { part: "history", name: "Chat history", icon: "chat", detail: (n) => `${plural(n, "conversation")}, yours to read` },
];

/**
 * The import page's first section (X121): what the file is, and a switch for each part it
 * holds. A Vizierfile alone has no parts: the agent starts fresh with its settings.
 */
export function ImportFileSection({ id, agentName, facts, newer, parts, chosen, onChosen, freshWith }: ImportFileSectionProps) {
  const held = ROWS.filter((row) => (parts[row.part]?.count ?? 0) > 0);
  return (
    <SettingsSection id={id} title="From the file" description={held.length ? "Untick what you’d rather leave behind." : "Only the agent itself."}>
      <p className="type-small text-muted">{facts}</p>
      {newer && (
        <Notice title={`Made by a newer Vizier (${newer.version}${newer.current ? `; this is ${newer.current}` : ""})`}>
          Settings this version doesn’t know are left out.
        </Notice>
      )}
      {held.length === 0 ? (
        <p className="type-small text-muted">
          No memories, journal or files: {agentName} starts fresh{freshWith ? <> with {freshWith}</> : null}.
        </p>
      ) : (
        <EntryList aria-label="What comes from the file">
          {held.map(({ part, name, icon, detail }) => {
            const size = parts[part]!;
            const on = chosen.includes(part);
            return (
              <EntryRow
                key={part}
                lead={<Icon name={icon} />}
                name={name}
                detail={detail(size.count, size.bytes, agentName)}
                off={!on || undefined}
                action={
                  <Switch
                    aria-label={name}
                    checked={on}
                    onCheckedChange={(next) => onChosen(next ? [...chosen, part] : chosen.filter((p) => p !== part))}
                  />
                }
              />
            );
          })}
        </EntryList>
      )}
    </SettingsSection>
  );
}

function plural(n: number, one: string, many = `${one}s`): string {
  return `${n.toLocaleString()} ${n === 1 ? one : many}`;
}

function size(bytes: number): string {
  if (bytes < 1000) return `${bytes} B`;
  const units = ["KB", "MB", "GB"];
  let value = bytes / 1000;
  let unit = 0;
  while (value >= 1000 && unit < units.length - 1) {
    value /= 1000;
    unit += 1;
  }
  return `${value < 10 ? value.toFixed(1) : Math.round(value)} ${units[unit]}`;
}
