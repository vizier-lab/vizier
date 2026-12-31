import type { ReactNode } from "react";
import { cx } from "../../lib/cx";

/** Mac's modifier signs are too small to read in the mono face. */
const keyType = (keys?: string) => (keys && /[⌃⌥⇧⌘]/.test(keys) ? "type-ui-medium tracking-wide" : "type-mono-xs");

export type ShortcutRowProps = {
  name: string;
  /** What it does or when, or that the keys were changed. */
  detail?: ReactNode;
  /** The detail says why the keys don't work. */
  failed?: boolean;
  /** The keys as they are read, "Ctrl K"; without them the row says "Not set". */
  keys?: string;
  /** Starts recording. Without it the keys can't be changed, and are only shown. */
  onRecord?: () => void;
  /** Given while new keys are being pressed: the row opens under it. */
  recording?: {
    /** What is held down so far. */
    held?: string;
    /** What to press, or why the keys pressed can't be used. */
    note: ReactNode;
    failed?: boolean;
    /** Small buttons: Use it here, Remove keys, Cancel. */
    actions: ReactNode;
  };
};

/** One action and its keys, which are the row's only control. Goes in an `EntryList`. */
export function ShortcutRow({ name, detail, failed, keys, onRecord, recording }: ShortcutRowProps) {
  return (
    <li data-recording={recording ? "" : undefined} className={cx("flex min-w-0 flex-col rounded-md transition-colors", recording ? "bg-surface" : "hover:bg-surface")}>
      <div className="group flex min-h-42 min-w-0 flex-wrap items-center gap-x-12 gap-y-2 px-8 py-6 @min-[480px]:flex-nowrap">
        <span className="min-w-0 flex-1 truncate type-ui-medium text-fg @min-[480px]:flex-initial">{name}</span>
        {detail != null && (
          <span
            className={cx(
              "order-last min-w-0 basis-full type-small @min-[480px]:order-none @min-[480px]:flex-1 @min-[480px]:basis-0 @min-[480px]:truncate",
              failed ? "text-failed-text" : "text-muted",
            )}
          >
            {detail}
          </span>
        )}
        {onRecord ? (
          <button
            type="button"
            onClick={onRecord}
            aria-label={recording ? `Press the new keys for ${name}` : `${name}: ${keys ?? "not set"}. Change`}
            className={cx(
              "ml-auto h-28 min-w-44 shrink-0 rounded-sm border px-8 whitespace-nowrap transition-colors",
              recording
                ? cx("border-live well text-fg shadow-well", keyType(recording.held))
                : keys
                  ? cx("border-border-strong key text-fg shadow-key active:translate-y-1 active:shadow-none hover:border-border-hover hover:bg-raised", keyType(keys))
                  : "border-transparent type-small text-faint group-hover:border-border-strong hover:bg-raised focus-visible:border-border-strong",
            )}
          >
            {recording ? recording.held || "Press keys" : (keys ?? "Not set")}
          </button>
        ) : (
          <kbd className={cx("ml-auto shrink-0 pr-8 whitespace-nowrap text-muted", keyType(keys))}>{keys}</kbd>
        )}
      </div>
      {recording && (
        <div className="flex flex-wrap items-center gap-8 px-8 pb-12">
          <p role="status" className={cx("min-w-0 flex-[1_1_220px] type-small-para", recording.failed ? "text-failed-text" : "text-muted")}>
            {recording.note}
          </p>
          {recording.actions}
        </div>
      )}
    </li>
  );
}
