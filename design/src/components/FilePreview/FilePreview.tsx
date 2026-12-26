import { useId, useState, type HTMLAttributes, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import type { IconName } from "../../icons/map";
import { cx } from "../../lib/cx";
import { IconButton } from "../IconButton/IconButton";

export type FilePreviewProps = {
  name: string;
  /** Dialog: a short note beside the name ("First 256 KB"). Inline: "4 KB · from Archivist · 14:02". */
  meta?: ReactNode;
  /** The Table/Text switch. In the header on the dialog, above the body inline. */
  viewBar?: ReactNode;
  /** The file itself: a Table, text, an image. */
  children: ReactNode;
  /**
   * Dialog: `fit` gives the file the whole stage on a quiet ground and never scrolls it (a picture,
   * a PDF, a player, a note that there is no preview); `document` sets it on the page at a readable
   * width and scrolls.
   */
  stage?: "fit" | "document";
  /** Dialog: where the file is from, where it is used, what can be done with it. Closed until asked for. */
  details?: ReactNode;
  /** Dialog: controlled, whether the details show. Left out, they open and close by themselves. */
  detailsOpen?: boolean;
  defaultDetailsOpen?: boolean;
  onDetailsOpenChange?: (open: boolean) => void;
  /** The files it is one of: "3 of 14". */
  files?: { name: string; current?: boolean; onSelect: () => void }[];
  /** How many there are when `files` holds only those loaded so far. */
  total?: number;
  onPrevious?: () => void;
  onNext?: () => void;
  /** Dialog: a button in words before the icons, for the one thing to do with this file: Promote. */
  action?: ReactNode;
  /** Dialog: starts a message about this file, where there is a conversation to write in. */
  onReply?: () => void;
  /** Left out for a file that can't be reached. */
  onDownload?: () => void;
  onOpenInTab?: () => void;
  onClose: () => void;
  /**
   * Dialog: over the whole window, for documents (wrap it in `Modal` with `fill`). Fitted: a box the
   * size of its file, for pictures, video, sound and notes (wrap it in a plain `Modal`). Inline: in
   * the conversation, compact.
   */
  look?: "dialog" | "fitted" | "inline";
} & HTMLAttributes<HTMLDivElement>;

/** A file at full size (X37): the same one wherever a file is pressed. */
export function FilePreview({ look = "dialog", ...props }: FilePreviewProps) {
  return look === "inline" ? <InlinePreview {...props} /> : <DialogPreview {...props} fitted={look === "fitted"} />;
}

/** What the stage says in place of a file it can't show: no preview for its type, or it is gone. */
export function FilePreviewNote({ icon = "file", title, message, action }: { icon?: IconName; title: ReactNode; message?: ReactNode; action?: ReactNode }) {
  return (
    <div role={icon === "alert" ? "alert" : undefined} className="flex max-w-360 flex-col items-center gap-8 text-center">
      <Icon name={icon} size={28} tone={icon === "alert" ? "failed" : "faint"} />
      <p className="pt-4 type-body-strong text-fg">{title}</p>
      {message && <p className="type-ui-para text-muted">{message}</p>}
      {action && <div className="pt-8">{action}</div>}
    </div>
  );
}

type LookProps = Omit<FilePreviewProps, "look">;

const at = (files: LookProps["files"]) => (files ? files.findIndex((f) => f.current) + 1 : 0);

function DialogPreview({
  fitted,
  name,
  meta,
  viewBar,
  children,
  stage = "document",
  details,
  detailsOpen,
  defaultDetailsOpen = false,
  onDetailsOpenChange,
  files,
  total,
  onPrevious,
  onNext,
  action,
  onReply,
  onDownload,
  onOpenInTab,
  onClose,
  className,
  ...rest
}: LookProps & { fitted: boolean }) {
  const panel = useId();
  const [own, setOwn] = useState(defaultDetailsOpen);
  const shown = details != null && (detailsOpen ?? own);
  const toggle = () => {
    if (detailsOpen === undefined) setOwn(!shown);
    onDetailsOpenChange?.(!shown);
  };
  const many = files !== undefined && files.length > 1;
  const note = [many && `${at(files).toLocaleString("en-US")} of ${Math.max(files.length, total ?? 0).toLocaleString("en-US")}`, meta].filter(Boolean);
  // On a wrapper: an IconButton brings its own position and display, which these would fight.
  // A fitted box is as wide as its file, so where the steps go follows the window, not the box.
  const step = cx(
    "absolute z-10 flex rounded-pill border border-border-strong bg-panel bottom-16",
    fitted
      ? "min-[620px]:top-1/2 min-[620px]:bottom-auto min-[620px]:-translate-y-1/2"
      : "@min-[620px]:top-1/2 @min-[620px]:bottom-auto @min-[620px]:-translate-y-1/2",
  );
  const header = (
    <header className="flex min-h-60 shrink-0 items-center gap-4 border-b border-border pr-12 pl-20">
      <div className="flex min-w-0 flex-1 flex-col gap-2 pr-8 @min-[620px]:flex-row @min-[620px]:items-baseline @min-[620px]:gap-10">
        <h2 className="min-w-0 truncate type-body-strong text-fg" title={name}>
          {name}
        </h2>
        {note.length > 0 && (
          <p className="flex min-w-0 gap-10 type-small whitespace-nowrap tabular-nums text-faint" aria-live="polite">
            {note.map((n, i) => (
              <span key={i} className={i === 0 ? "shrink-0" : "truncate"}>{n}</span>
            ))}
          </p>
        )}
      </div>
      {viewBar && <div className="flex shrink-0 items-center pr-4">{viewBar}</div>}
      {action && <div className="flex shrink-0 items-center pr-4">{action}</div>}
      {onReply && <IconButton variant="ghost" icon="reply" aria-label="Reply about this file" title="Reply about this file" onClick={onReply} />}
      {details != null && (
        <IconButton variant="ghost" icon="info" aria-label="Details" title="Details" selected={shown} aria-expanded={shown} aria-controls={shown ? panel : undefined} onClick={toggle} />
      )}
      {onOpenInTab && (
        <span className="hidden @min-[620px]:flex">
          <IconButton variant="ghost" icon="arrow-up-right" aria-label="Open in new tab" title="Open in new tab" onClick={onOpenInTab} />
        </span>
      )}
      {onDownload && <IconButton variant="ghost" icon="download" aria-label="Download" title="Download" onClick={onDownload} />}
      <IconButton variant="ghost" icon="close" aria-label="Close preview" title="Close" onClick={onClose} />
    </header>
  );
  const steps = (
    <>
      {onPrevious && (
        <span className={cx(step, "left-16")}>
          <IconButton variant="ghost" icon="chevron-left" aria-label="Previous file" title="Previous file" onClick={onPrevious} className="rounded-pill!" />
        </span>
      )}
      {onNext && (
        <span className={cx(step, "right-16")}>
          <IconButton variant="ghost" icon="chevron-right" aria-label="Next file" title="Next file" onClick={onNext} className="rounded-pill!" />
        </span>
      )}
    </>
  );
  if (fitted) {
    // What a picture or a player may take: the window less the box's own header, padding and side parts.
    const room = cx(
      "[--fit-h:calc(92vh-96px)] [--fit-w:calc(94vw-34px)]",
      many && "max-[619px]:[--fit-h:calc(92vh-144px)] min-[620px]:[--fit-w:calc(94vw-98px)]",
      shown && (many ? "min-[620px]:[--fit-w:calc(94vw-398px)]" : "min-[620px]:[--fit-w:calc(94vw-334px)]"),
    );
    return (
      <div
        className={cx("relative flex w-max max-w-[94vw] min-w-[min(360px,94vw)] flex-col overflow-hidden rounded-xl border border-border-strong bg-panel shadow-dialog", room, className)}
        {...rest}
      >
        {/* Takes the box's width and gives none of its own, so a long name never widens the box. */}
        <div className="@container w-0 min-w-full">{header}</div>
        <div className={cx("relative flex min-h-0", shown && "min-h-[min(420px,60vh)]")}>
          <div className="relative flex min-w-0 flex-auto">
            <div
              role="region"
              aria-label={name}
              tabIndex={0}
              className={cx(
                "flex min-h-120 min-w-0 flex-auto flex-col items-center justify-center bg-surface p-16 outline-none focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-live",
                "[&_img]:max-h-(--fit-h) [&_img]:max-w-(--fit-w) [&_video]:max-h-(--fit-h) [&_video]:max-w-(--fit-w)",
                many && "pb-48 min-[620px]:px-48 min-[620px]:pb-16",
              )}
            >
              {children}
            </div>
            {steps}
          </div>
          {shown && (
            <aside id={panel} aria-label="Details" className="absolute inset-0 z-20 bg-panel min-[620px]:static min-[620px]:w-300 min-[620px]:shrink-0 min-[620px]:border-l min-[620px]:border-border">
              {/* As tall as the file beside it, scrolling past that. */}
              <div className="flex h-full flex-col gap-24 overflow-y-auto p-20 min-[620px]:h-0 min-[620px]:min-h-full">{details}</div>
            </aside>
          )}
        </div>
      </div>
    );
  }
  return (
    <div className={cx("@container flex size-full min-w-0 flex-col overflow-hidden bg-panel", className)} {...rest}>
      {header}
      <div className="relative flex min-h-0 flex-1">
        <div className="relative flex min-w-0 flex-1">
          <div
            role="region"
            aria-label={name}
            // Scrolls by keyboard, and takes the focus when a step button goes away at the last file.
            tabIndex={0}
            className={cx(
              "flex min-w-0 flex-1 flex-col outline-none focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-live",
              stage === "fit" ? "overflow-hidden bg-surface" : "overflow-auto",
              many && "pb-48 @min-[620px]:px-48 @min-[620px]:pb-0",
            )}
          >
            {stage === "fit" ? (
              <div className="flex min-h-0 flex-1 items-center justify-center p-16 @min-[620px]:p-24">{children}</div>
            ) : (
              <div className="mx-auto w-full max-w-860 px-16 py-24 @min-[620px]:px-24 @min-[620px]:py-32">{children}</div>
            )}
          </div>
          {steps}
        </div>
        {shown && (
          <aside
            id={panel}
            aria-label="Details"
            className="absolute inset-0 z-10 flex flex-col gap-24 overflow-y-auto bg-panel p-20 @min-[620px]:static @min-[620px]:w-300 @min-[620px]:shrink-0 @min-[620px]:border-l @min-[620px]:border-border"
          >
            {details}
          </aside>
        )}
      </div>
    </div>
  );
}

function InlinePreview({
  name,
  meta,
  viewBar,
  children,
  files,
  onPrevious,
  onNext,
  action: _action,
  onReply: _onReply,
  onDownload,
  onOpenInTab,
  onClose,
  total: _total,
  stage: _stage,
  details: _details,
  detailsOpen: _detailsOpen,
  defaultDetailsOpen: _defaultDetailsOpen,
  onDetailsOpenChange: _onDetailsOpenChange,
  className,
  ...rest
}: LookProps) {
  return (
    <div className={cx("flex flex-col overflow-hidden rounded-xl border border-border-strong bg-surface", className)} {...rest}>
      <header className="flex items-center gap-12 border-b border-border px-16 py-12">
        <div className="flex min-w-0 flex-1 flex-col gap-2">
          <h2 className="truncate type-code-medium text-fg">{name}</h2>
          {meta && <p className="truncate type-mono-xs text-faint">{meta}</p>}
        </div>
        {onDownload && (
          <button type="button" onClick={onDownload} className="rounded-xs type-ui-medium text-fg hover:underline">
            Download
          </button>
        )}
        {onOpenInTab && <IconButton variant="ghost" size="sm" icon="arrow-up-right" aria-label="Open in new tab" onClick={onOpenInTab} />}
        <IconButton variant="ghost" size="sm" icon="close" aria-label="Close preview" onClick={onClose} />
      </header>
      {viewBar && <div className="flex items-center gap-12 border-b border-border px-16 py-8">{viewBar}</div>}
      <div className="flex min-h-0 flex-1 overflow-auto px-16 py-12">
        <div className="m-auto max-w-full">{children}</div>
      </div>
      {(onPrevious || onNext || files) && (
        <footer className="border-t border-border px-16 py-10">
          <div className="flex items-center gap-12">
            <button type="button" onClick={onPrevious} disabled={!onPrevious} className="inline-flex items-center gap-4 rounded-xs type-ui text-fg disabled:opacity-40">
              <Icon name="chevron-left" size={13} /> Previous
            </button>
            <div className="flex min-w-0 flex-1 items-center justify-center">
              {files && (
                <span className="type-mono-xs text-faint">
                  {at(files)} of {files.length} files in this reply
                </span>
              )}
            </div>
            <button type="button" onClick={onNext} disabled={!onNext} className="inline-flex items-center gap-4 rounded-xs type-ui text-fg disabled:opacity-40">
              Next <Icon name="chevron-right" size={13} />
            </button>
          </div>
        </footer>
      )}
    </div>
  );
}
