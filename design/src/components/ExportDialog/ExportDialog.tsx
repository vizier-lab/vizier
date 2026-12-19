import { Fragment, useEffect, useState } from "react";
import { Icon } from "../../icons/Icon";
import type { IconName } from "../../icons/map";
import { Dialog } from "../Dialog/Dialog";
import { DotLoader } from "../DotLoader/DotLoader";
import { EntryList } from "../EntryList/EntryList";
import { EntryRow } from "../EntryRow/EntryRow";
import { Switch } from "../Switch/Switch";

export type ExportPart = "memories" | "journal" | "artifacts" | "history";

export type ExportChoice = { parts: ExportPart[]; schedules: boolean; triggers: boolean };

/** What the agent holds, as the export summary gives it. */
export type ExportFacts = {
  parts: Partial<Record<ExportPart, { count: number; bytes: number }>>;
  schedules: number;
  triggers: number;
  /** The integrations and secrets the agent needs, named in the file without their keys. */
  integrations: number;
  secrets: number;
  historyAllowed: boolean;
  /** Why chat history can't go, when it can't. */
  historyReason?: string;
  /** People other than the one exporting who wrote in the agent's conversations. */
  otherAuthors: number;
};

export type ExportDialogProps = {
  open: boolean;
  agentName: string;
  agentId: string;
  /** Absent while the summary loads. */
  facts?: ExportFacts;
  /** The file is being made: the choices give way to the packing line. */
  packing?: boolean;
  onExport: (choice: ExportChoice) => void;
  onCancel: () => void;
};

const DEFAULT: ExportChoice = { parts: ["memories", "journal", "artifacts"], schedules: false, triggers: false };

const ROWS: { part: ExportPart; name: string; icon: IconName; noun: (n: number) => string }[] = [
  { part: "memories", name: "Memories", icon: "memory", noun: (n) => plural(n, "document") },
  { part: "journal", name: "Learning journal", icon: "notebook-pen", noun: (n) => plural(n, "entry", "entries") },
  { part: "artifacts", name: "Artifacts", icon: "folder", noun: (n) => plural(n, "file") },
  { part: "history", name: "Chat history", icon: "chat", noun: (n) => plural(n, "conversation") },
];

/**
 * Config's Export… (X120): what always goes in one line, a switch per thing that can come along,
 * and the file it saves. Without any part it saves a Vizierfile alone.
 */
export function ExportDialog({ open, agentName, agentId, facts, packing, onExport, onCancel }: ExportDialogProps) {
  const [choice, setChoice] = useState<ExportChoice>(DEFAULT);
  useEffect(() => {
    if (open) setChoice(DEFAULT);
  }, [open]);

  const has = (part: ExportPart) => choice.parts.includes(part);
  const toggle = (part: ExportPart, on: boolean) =>
    setChoice((c) => ({ ...c, parts: on ? [...c.parts, part] : c.parts.filter((p) => p !== part) }));

  if (packing) {
    return (
      <Dialog open={open} title={`Exporting ${agentName}`} confirmLabel="" onConfirm={() => {}} onCancel={onCancel}>
        <p className="flex items-center gap-10 type-body text-fg">
          <DotLoader />
          Packing {has("artifacts") ? "memories and artifacts" : "memories"}…
        </p>
        <p className="type-small text-muted">You can close this. The download starts when it's ready.</p>
      </Dialog>
    );
  }

  const lean = choice.parts.length === 0;
  const bytes = choice.parts.reduce((sum, part) => sum + (facts?.parts[part]?.bytes ?? 0), 0);
  return (
    <Dialog
      open={open}
      size="form"
      title={`Export ${agentName}`}
      confirmLabel="Export"
      confirmIcon="download"
      confirmDisabled={!facts}
      onConfirm={() => onExport(choice)}
      onCancel={onCancel}
    >
      <p className="type-body text-fg">
        Always in the file: settings, prompt, skills and functions, and the names of what {agentName} needs
        {facts && needs(facts) ? (
          <>
            : <b>{needs(facts)}</b>
          </>
        ) : null}
        . Keys and secret values never leave this install.
      </p>
      <EntryList aria-label="What goes with it">
        {ROWS.map(({ part, name, icon, noun }) => {
          const count = facts?.parts[part]?.count;
          const blocked = part === "history" && facts && !facts.historyAllowed;
          const detail = blocked
            ? facts.historyReason
            : count === undefined
              ? "Counting…"
              : part === "artifacts"
                ? `${noun(count)}, ${size(facts?.parts.artifacts?.bytes ?? 0)}`
                : noun(count);
          return (
            <Fragment key={part}>
              <EntryRow
                lead={<Icon name={icon} />}
                name={name}
                detail={detail}
                off={blocked || undefined}
                action={
                  <Switch aria-label={name} checked={has(part) && !blocked} disabled={!facts || blocked} onCheckedChange={(on) => toggle(part, on)} />
                }
              />
              {part === "history" && has("history") && facts && facts.otherAuthors > 0 && (
                <li className="px-8 pb-8 type-small text-muted">
                  Includes what {plural(facts.otherAuthors, "other person", "other people")} wrote to {agentName}. Anyone with the file can read it.
                </li>
              )}
            </Fragment>
          );
        })}
        <EntryRow
          lead={<Icon name="calendar" />}
          name="Schedules"
          detail={facts ? `${facts.schedules}, on or off as they are` : "Counting…"}
          action={<Switch aria-label="Schedules" checked={choice.schedules} disabled={!facts} onCheckedChange={(on) => setChoice((c) => ({ ...c, schedules: on }))} />}
        />
        <EntryRow
          lead={<Icon name="zap" />}
          name="Triggers"
          detail={facts ? `${facts.triggers}, on or off as they are` : "Counting…"}
          action={<Switch aria-label="Triggers" checked={choice.triggers} disabled={!facts} onCheckedChange={(on) => setChoice((c) => ({ ...c, triggers: on }))} />}
        />
      </EntryList>
      <p className="type-body text-fg">
        {lean ? (
          <>
            Saves <b className="type-code">{agentName}.Vizierfile</b>, a few kilobytes.
          </>
        ) : (
          <>
            Saves <b className="type-code">{agentId}.vz</b>, about {size(bytes)} before compression.
          </>
        )}
      </p>
    </Dialog>
  );
}

function needs(facts: ExportFacts): string {
  const parts = [];
  if (facts.integrations) parts.push(plural(facts.integrations, "integration"));
  if (facts.secrets) parts.push(plural(facts.secrets, "secret"));
  return parts.join(" and ");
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
