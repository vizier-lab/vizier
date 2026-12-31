import type { ButtonHTMLAttributes, HTMLAttributes, ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { IconButton } from "../IconButton/IconButton";
import { DotField } from "../DotField/DotField";
import { DotLoader } from "../DotLoader/DotLoader";
import { fileExtension } from "../FileTypeTag/FileTypeTag";
import { PictureLight } from "../PictureLight/PictureLight";

/** What a card can draw of its file. */
export type FileCardPreview =
  | { kind: "image"; src: string; alt?: string }
  /** The first lines of a text file (markdown, json, plain text). */
  | { kind: "lines"; text: string }
  /** The first rows of a table; the first row is its header. */
  | { kind: "table"; rows: string[][] };

export type FileCardProps = {
  name: string;
  /** "18 KB". */
  size?: string;
  /** Left out, the card shows the file's name where a picture would be. */
  preview?: FileCardPreview;
  /** The preview is on its way. */
  loading?: boolean;
  /** `open` shows it in the preview; `download` saves it (a file nothing here can draw). */
  action: "open" | "download";
  /** The file can't be reached. */
  failed?: boolean;
  /** The name is a title, not a file name (a web page): no type is read from it. */
  untyped?: boolean;
  /** `strip` is the small card on a message; `gallery` fills its column in a `FileGallery`. */
  look?: "strip" | "gallery";
  /** After the type, in place of the size: "2 hours ago". */
  meta?: string;
  /** Gallery: a MoreMenu in the corner, shown on hover and focus, and always where nothing can hover. */
  menu?: ReactNode;
  /** What to say when it failed: "couldn't load" by default. */
  failedLabel?: string;
  /** The agent that drew this picture just now: it shows through the dots its `DrawingCard` had. */
  drawnBy?: string;
  onOpen?: () => void;
  /** Strip: a button in the corner that starts a message about this file. */
  onReply?: () => void;
} & Omit<ButtonHTMLAttributes<HTMLButtonElement>, "onClick">;

function Preview({ name, preview, loading, look, drawnBy }: Pick<FileCardProps, "name" | "preview" | "loading" | "look" | "drawnBy">) {
  if (drawnBy && (loading || preview?.kind === "image"))
    return (
      <span className="relative block size-full">
        <DotField agentId={drawnBy} label={loading ? `Loading ${name}` : undefined} />
        {preview?.kind === "image" && (
          <img
            src={preview.src}
            alt={preview.alt ?? ""}
            data-picture-src
            className="absolute inset-0 size-full animate-picture-arrive object-cover object-top face-dots [--face-pitch:var(--vz-space-8)] motion-reduce:animate-none"
          />
        )}
      </span>
    );
  if (loading)
    return (
      <span className="flex size-full items-center justify-center">
        <DotLoader tone="muted" label={`Loading ${name}`} />
      </span>
    );
  if (!preview)
    return (
      <span className="flex size-full flex-col gap-4 overflow-hidden px-10 py-8 text-left">
        <Icon name="file" size={look === "gallery" ? 18 : 13} tone="faint" />
        <span className={cx("text-soft [overflow-wrap:anywhere]", look === "gallery" ? "line-clamp-4 pt-4 type-ui-medium" : "line-clamp-3 type-small-medium")}>{name}</span>
      </span>
    );
  if (preview.kind === "image")
    // Cropped from the top, as in the gallery: a tall picture keeps its subject in frame.
    return <img src={preview.src} alt={preview.alt ?? ""} data-picture-src className="size-full object-cover object-top" />;
  if (preview.kind === "table")
    return (
      <span className="block size-full overflow-hidden px-8 py-6 text-left fade-bottom">
        {preview.rows.slice(0, look === "gallery" ? 12 : 6).map((r, i) => (
          <span key={i} className={cx("block truncate type-mono-xs", i === 0 ? "text-soft" : "text-muted")}>
            {r.join(", ")}
          </span>
        ))}
      </span>
    );
  return (
    <span className="block size-full overflow-hidden px-8 py-6 text-left whitespace-pre type-mono-xs text-muted fade-bottom">
      {preview.text.split("\n").slice(0, look === "gallery" ? 12 : 8).join("\n")}
    </span>
  );
}

/** A file on a message, under the trail or in a gallery (D68): what it looks like, its name, type and size. */
export function FileCard({ name, size, preview, loading, action, failed, untyped, look = "strip", meta, menu, failedLabel = "couldn't load", drawnBy, onOpen, onReply, className, ...rest }: FileCardProps) {
  const named = !preview && !loading && !failed;
  const gallery = look === "gallery";
  const picture = !failed && preview?.kind === "image" ? preview.src : undefined;
  const lit = !!picture;
  const about = [!untyped && fileExtension(name), meta ?? size].filter(Boolean).join(" · ");
  const card = (
    <button
      type="button"
      onClick={onOpen}
      aria-label={`${action === "open" ? "Open" : "Download"} ${name}`}
      // The preview on hover says the name.
      title={picture ? undefined : name}
      data-picture={picture ? (gallery ? "beside" : "over") : undefined}
      data-picture-name={picture ? name : undefined}
      data-picture-meta={picture ? about : undefined}
      className={cx(
        "flex flex-col overflow-hidden rounded-lg border text-left transition-colors",
        lit && "relative isolate",
        gallery ? "w-full min-w-0 flex-1" : "w-132 shrink-0 snap-start",
        // The card is what you press, so it is a key; one that failed has nothing to open.
        failed && !gallery ? "border-failed-line bg-failed-bg" : "key border-border-strong shadow-key hover:border-border-hover active:translate-y-1 active:shadow-none",
        !gallery && className,
      )}
      {...rest}
    >
      {lit && (
        <span className={cx("absolute inset-x-0 bottom-0 -z-10", gallery ? "h-120" : "h-80")}>
          <PictureLight bar="under" pictures={[{ src: picture }]} />
        </span>
      )}
      <span className={cx("block w-full", lit ? cx("picture-melt", !gallery && "[--picture-melt:var(--vz-space-24)]") : "border-b border-border bg-surface", gallery ? "relative aspect-4/3 grow" : "h-74")}>
        {failed ? (
          <span className="flex size-full items-center justify-center">
            <Icon name="alert" size={gallery ? 20 : 16} tone="failed" />
          </span>
        ) : gallery ? (
          <span className="absolute inset-0">
            <Preview name={name} preview={preview} loading={loading} look={look} />
          </span>
        ) : (
          <Preview name={name} preview={preview} loading={loading} drawnBy={drawnBy} />
        )}
      </span>
      <span className={cx("flex min-w-0 flex-col", gallery ? "w-full gap-2 px-12 py-10" : "px-8 py-6", menu != null && "pr-32")}>
        {!named && <span className={cx("truncate text-fg", gallery ? "type-small-medium" : "type-small")}>{name}</span>}
        <span className={cx("flex items-center gap-4", gallery ? "type-small" : "type-mono-xs", failed ? "text-failed-text" : lit ? "text-soft" : "text-faint")}>
          <span className="min-w-0 truncate">{failed ? failedLabel : about}</span>
          {action === "download" && !failed && <Icon name="download" size={11} className="ml-auto shrink-0" />}
        </span>
      </span>
    </button>
  );
  if (!gallery) {
    if (!onReply || failed) return card;
    return (
      <div className="group/file relative shrink-0 snap-start">
        {card}
        <span className="absolute top-4 right-4 flex rounded-sm bg-panel opacity-0 transition-opacity group-focus-within/file:opacity-100 group-hover/file:opacity-100 pointer-coarse:opacity-100">
          <IconButton size="sm" icon="reply" aria-label={`Reply about ${name}`} title="Reply about this file" onClick={onReply} />
        </span>
      </div>
    );
  }
  return (
    <div className={cx("group/file relative flex min-w-0", className)}>
      {card}
      {menu != null && (
        <span className="absolute right-4 bottom-8 opacity-0 transition-opacity group-focus-within/file:opacity-100 group-hover/file:opacity-100 has-aria-expanded:opacity-100 pointer-coarse:opacity-100">
          {menu}
        </span>
      )}
    </div>
  );
}

/** Where a picture an agent is drawing will be, the size of its card in a strip. */
export function DrawingCard({ agentId, className, ...rest }: { agentId: string } & HTMLAttributes<HTMLDivElement>) {
  return (
    <div className={cx("flex w-132 shrink-0 snap-start flex-col overflow-hidden rounded-lg border border-border-strong key shadow-key", className)} {...rest}>
      <span className="block h-74 w-full">
        <DotField agentId={agentId} />
      </span>
      <span role="status" className="flex min-w-0 flex-col px-8 py-6">
        <span className="truncate type-small text-fg">Drawing a picture</span>
        <span className="type-mono-xs text-faint">in progress</span>
      </span>
    </div>
  );
}
