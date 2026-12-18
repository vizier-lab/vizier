import type { ReactNode } from "react";
import { EntryList } from "../EntryList/EntryList";
import { EntryRow } from "../EntryRow/EntryRow";
import { Switch } from "../Switch/Switch";
import { TextField } from "../TextField/TextField";

export type CleanupKindRowProps = {
  name: string;
  /** What it removes, in a line. */
  detail?: ReactNode;
  /** The period in days, or null when this cleanup is off. */
  days: number | null;
  /** What the days field is called: "Delete after". */
  daysLabel: string;
  /** The text in the days field while it is being edited; defaults to `days`. */
  draft?: string;
  /** Leave out for the read-only rows of a server, whose config file sets the period. */
  onChange?: (change: { on: boolean; draft: string }) => void;
  /** Under the days field: when it runs next, or when it first will once saved. */
  foot?: ReactNode;
  invalid?: boolean;
};

/**
 * One of the two cleanups (X119): a switch, and while it is on the period in days and when it
 * runs next. Read-only, it is one row with the period as its fact.
 */
export function CleanupKindRow({ name, detail, days, daysLabel, draft, onChange, foot, invalid }: CleanupKindRowProps) {
  const on = days !== null;
  if (!onChange) return <EntryRow name={name} detail={detail} fact={on ? `After ${days} days` : "Off"} off={!on} />;
  const text = draft ?? (days === null ? "" : String(days));
  return (
    <>
      <EntryRow name={name} detail={detail} action={<Switch aria-label={name} checked={on} onCheckedChange={(next) => onChange({ on: next, draft: text })} />} />
      {on && (
        <div className="flex flex-col gap-6 px-16 pb-12">
          <TextField
            className="w-200"
            label={daysLabel}
            inputMode="numeric"
            suffix="days"
            value={text}
            invalid={invalid}
            helper={invalid ? "A whole number of days from 1 to 3650." : undefined}
            onChange={(e) => onChange({ on: true, draft: e.target.value })}
          />
          {foot && <p className="type-small text-muted">{foot}</p>}
        </div>
      )}
    </>
  );
}

export type CleanupSkip = { reason: string; count: number };

export type CleanupCountsProps = {
  "aria-label": string;
  conversations?: number;
  messages?: number;
  /** Channels the messages came from. */
  channels?: number;
  filesCleared?: number;
  files?: number;
  /** Under the file count: "2.3 GB freed". */
  filesDetail?: ReactNode;
  skipped?: CleanupSkip[];
  /** Left out where errors aren't counted, as in a preview. */
  errors?: number;
  errorMessages?: string[];
};

const n = (x: number) => x.toLocaleString("en-GB");

/**
 * What a cleanup removed, or would: one number per row. Kinds that didn't run are left out, and
 * Skipped folds open to say why.
 */
export function CleanupCounts({ conversations, messages, channels, filesCleared, files, filesDetail, skipped, errors, errorMessages, ...rest }: CleanupCountsProps) {
  const skippedTotal = skipped?.reduce((sum, s) => sum + s.count, 0) ?? 0;
  return (
    <EntryList aria-label={rest["aria-label"]}>
      {conversations !== undefined && <EntryRow name="Conversations deleted" fact={n(conversations)} />}
      {messages !== undefined && messages > 0 && (
        <EntryRow name="Messages trimmed" detail={channels ? `From ${channels === 1 ? "1 channel" : `${n(channels)} channels`}` : undefined} fact={n(messages)} />
      )}
      {filesCleared !== undefined && <EntryRow name="Conversations with files cleared" fact={n(filesCleared)} />}
      {files !== undefined && <EntryRow name="Files removed" detail={filesDetail} fact={n(files)} />}
      {skippedTotal > 0 && (
        <EntryRow name="Skipped" fact={`${n(skippedTotal)}, tried again next run`} tone="waiting">
          {skipped!.map((s) => (
            <p key={s.reason} className="type-small text-muted">
              {s.reason}: {n(s.count)}
            </p>
          ))}
        </EntryRow>
      )}
      {errors !== undefined &&
        (errors > 0 && errorMessages?.length ? (
          <EntryRow name="Errors" fact={n(errors)} tone="failed">
            {errorMessages.map((m) => (
              <p key={m} className="type-small text-muted wrap-anywhere">
                {m}
              </p>
            ))}
          </EntryRow>
        ) : (
          <EntryRow name="Errors" fact={errors > 0 ? n(errors) : "None"} tone={errors > 0 ? "failed" : undefined} />
        ))}
    </EntryList>
  );
}
