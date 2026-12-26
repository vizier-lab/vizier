import { createContext, useContext, type ButtonHTMLAttributes, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { IconButton } from "../IconButton/IconButton";
import { DotLoader } from "../DotLoader/DotLoader";
import { fileExtension } from "../FileTypeTag/FileTypeTag";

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
  onOpen?: () => void;
  /** Strip: a button in the corner that starts a message about this file. */
  onReply?: () => void;
} & Omit<ButtonHTMLAttributes<HTMLButtonElement>, "onClick">;

/** Cards inside a person's bubble sit on the page colour, so they stand off the bubble. */
export const FileCardOnSurface = createContext(false);

function Preview({ name, preview, loading, look }: Pick<FileCardProps, "name" | "preview" | "loading" | "look">) {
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
    return <img src={preview.src} alt={preview.alt ?? ""} className="size-full object-cover object-top" />;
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
export function FileCard({ name, size, preview, loading, action, failed, untyped, look = "strip", meta, menu, failedLabel = "couldn't load", onOpen, onReply, className, ...rest }: FileCardProps) {
  const onSurface = useContext(FileCardOnSurface);
  const named = !preview && !loading && !failed;
  const gallery = look === "gallery";
  const card = (
    <button
      type="button"
      onClick={onOpen}
      aria-label={`${action === "open" ? "Open" : "Download"} ${name}`}
      title={name}
      className={cx(
        "flex flex-col overflow-hidden rounded-lg border text-left transition-colors",
        gallery ? "w-full min-w-0 flex-1" : "w-132 shrink-0 snap-start",
        failed && !gallery
          ? "border-failed-line bg-failed-bg"
          : onSurface
            ? "border-border-strong bg-panel hover:border-border-hover"
            : gallery
              ? "border-border bg-panel hover:border-border-hover"
              : "border-border bg-surface hover:border-border-strong",
        !gallery && className,
      )}
      {...rest}
    >
      <span className={cx("block w-full", gallery ? "relative aspect-4/3 grow border-b border-border bg-surface" : "h-74", !gallery && (onSurface ? "border-b border-border bg-panel" : "bg-deck"))}>
        {failed ? (
          <span className="flex size-full items-center justify-center">
            <Icon name="alert" size={gallery ? 20 : 16} tone="failed" />
          </span>
        ) : gallery ? (
          <span className="absolute inset-0">
            <Preview name={name} preview={preview} loading={loading} look={look} />
          </span>
        ) : (
          <Preview name={name} preview={preview} loading={loading} />
        )}
      </span>
      <span className={cx("flex min-w-0 flex-col", gallery ? "w-full gap-2 px-12 py-10" : "px-8 py-6", menu != null && "pr-32")}>
        {!named && <span className={cx("truncate text-fg", gallery ? "type-small-medium" : "type-small")}>{name}</span>}
        <span className={cx("flex items-center gap-4", gallery ? "type-small" : "type-mono-xs", failed ? "text-failed-text" : "text-faint")}>
          <span className="min-w-0 truncate">{failed ? failedLabel : [!untyped && fileExtension(name), meta ?? size].filter(Boolean).join(" · ")}</span>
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
