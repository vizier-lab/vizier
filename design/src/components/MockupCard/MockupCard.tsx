import type { HTMLAttributes, ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import type { IconName } from "../../icons/map";
import { cx } from "../../lib/cx";
import { Button } from "../Button/Button";
import { IconButton } from "../IconButton/IconButton";

/** Asked: the person said what to change, and it has not changed yet. */
export type MockupState = "approved" | "asked" | "waiting" | "missing";

const STATE: Record<MockupState, { words: string; icon: IconName; text: string }> = {
  approved: { words: "Approved", icon: "circle-check", text: "text-faint" },
  asked: { words: "Changes asked for", icon: "circle-dashed", text: "text-faint" },
  waiting: { words: "Needs you", icon: "hand", text: "text-retrying" },
  missing: { words: "Not there yet", icon: "circle-x", text: "text-failed-text" },
};

export const mockupWords = (state: MockupState) => STATE[state].words;

export function MockupIcon({ state, className }: { state: MockupState; className?: string }) {
  return <Icon name={STATE[state].icon} size={14} className={cx("shrink-0", STATE[state].text, className)} />;
}

export function MockupStatus({ state, note }: { state: MockupState; /** Instead of the state's words: "Approved 31 Dec". */ note?: string }) {
  return (
    <span className={cx("inline-flex items-center gap-6 type-small whitespace-nowrap", STATE[state].text)}>
      <MockupIcon state={state} />
      {note ?? mockupWords(state)}
    </span>
  );
}

export type MockupActionsProps = {
  state: MockupState;
  onApprove?: () => void;
  onAskForChanges?: () => void;
  busy?: boolean;
};

/** The person's answers to a mockup, while it waits for one. */
export function MockupActions({ state, onApprove, onAskForChanges, busy }: MockupActionsProps) {
  if (state === "approved" || state === "missing") return null;
  return (
    <>
      {onAskForChanges && (
        <Button size="sm" onClick={onAskForChanges}>
          Ask for changes
        </Button>
      )}
      {onApprove && (
        <Button size="sm" variant="primary" loading={busy} onClick={onApprove}>
          Approve
        </Button>
      )}
    </>
  );
}

export type MockupCardProps = {
  name: string;
  /** The file, or the address. */
  source: string;
  note?: string;
  /** The page in small. Without one it is a link to somewhere else. */
  preview?: ReactNode;
  onOpen: () => void;
  /** Runs the page in the browser, where it can be used. */
  onOpenInBrowser?: () => void;
} & MockupActionsProps &
  HTMLAttributes<HTMLDivElement>;

/** What a story will look like, with the person's answer to it. The preview is a picture: it opens the mockup, and is not used here. */
export function MockupCard({ name, source, state, note, preview, onOpen, onOpenInBrowser, onApprove, onAskForChanges, busy, className, ...rest }: MockupCardProps) {
  return (
    <div role="group" aria-label={`Mockup: ${name}`} className={cx("flex flex-col items-start gap-14 sm:flex-row sm:items-center", className)} {...rest}>
      <button
        type="button"
        aria-label={`Open ${name}`}
        disabled={state === "missing"}
        onClick={onOpen}
        className="flex h-112 w-180 shrink-0 items-center justify-center overflow-hidden rounded-md border border-border-strong bg-surface text-faint transition-colors enabled:hover:border-faint"
      >
        {preview && state !== "missing" ? (
          <span aria-hidden inert className="pointer-events-none size-full">
            {preview}
          </span>
        ) : (
          <Icon name={state === "missing" ? "circle-x" : "external"} size={16} />
        )}
      </button>
      <div className="flex min-w-0 flex-col items-start gap-2">
        <div className="flex items-center gap-6">
          <button type="button" disabled={state === "missing"} onClick={onOpen} className="text-left type-ui-medium text-fg enabled:hover:underline">
            {name}
          </button>
          {onOpenInBrowser && state !== "missing" && <IconButton size="sm" variant="ghost" icon="globe" aria-label={`Open ${name} in the browser`} title="Open in browser" onClick={onOpenInBrowser} />}
        </div>
        <span className="type-mono-xs wrap-anywhere text-faint">{source}</span>
        <MockupStatus state={state} note={note} />
        <div className="flex flex-wrap gap-8 pt-6 empty:hidden">
          <MockupActions state={state} onApprove={onApprove} onAskForChanges={onAskForChanges} busy={busy} />
        </div>
      </div>
    </div>
  );
}
