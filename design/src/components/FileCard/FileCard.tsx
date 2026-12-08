import { createContext, useContext, type ButtonHTMLAttributes } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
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
  onOpen?: () => void;
} & Omit<ButtonHTMLAttributes<HTMLButtonElement>, "onClick">;

/** Cards inside a person's bubble sit on the page colour, so they stand off the bubble. */
export const FileCardOnSurface = createContext(false);

function Preview({ name, preview, loading }: Pick<FileCardProps, "name" | "preview" | "loading">) {
  if (loading)
    return (
      <span className="flex size-full items-center justify-center">
        <DotLoader tone="muted" label={`Loading ${name}`} />
      </span>
    );
  if (!preview)
    return (
      <span className="flex size-full flex-col gap-4 overflow-hidden px-10 py-8 text-left">
        <Icon name="file" size={13} tone="faint" />
        <span className="line-clamp-3 type-small-medium text-soft [overflow-wrap:anywhere]">{name}</span>
      </span>
    );
  if (preview.kind === "image")
    // Cropped from the top, as in the gallery: a tall picture keeps its subject in frame.
    return <img src={preview.src} alt={preview.alt ?? ""} className="size-full object-cover object-top" />;
  if (preview.kind === "table")
    return (
      <span className="block size-full overflow-hidden px-8 py-6 text-left fade-bottom">
        {preview.rows.slice(0, 6).map((r, i) => (
          <span key={i} className={cx("block truncate type-mono-xs", i === 0 ? "text-soft" : "text-muted")}>
            {r.join(", ")}
          </span>
        ))}
      </span>
    );
  return (
    <span className="block size-full overflow-hidden px-8 py-6 text-left whitespace-pre type-mono-xs text-muted fade-bottom">
      {preview.text.split("\n").slice(0, 8).join("\n")}
    </span>
  );
}

/** A file on a message or under the trail (D68): what it looks like, its name, type and size. */
export function FileCard({ name, size, preview, loading, action, failed, untyped, onOpen, className, ...rest }: FileCardProps) {
  const onSurface = useContext(FileCardOnSurface);
  const named = !preview && !loading && !failed;
  return (
    <button
      type="button"
      onClick={onOpen}
      aria-label={`${action === "open" ? "Open" : "Download"} ${name}`}
      title={name}
      className={cx(
        "flex w-132 shrink-0 snap-start flex-col overflow-hidden rounded-lg border text-left transition-colors",
        failed
          ? "border-failed-line bg-failed-bg"
          : onSurface
            ? "border-border-strong bg-panel hover:border-border-hover"
            : "border-border bg-surface hover:border-border-strong",
        className,
      )}
      {...rest}
    >
      <span className={cx("block h-74 w-full", onSurface ? "border-b border-border bg-panel" : "bg-deck")}>
        {failed ? (
          <span className="flex size-full items-center justify-center">
            <Icon name="alert" size={16} tone="failed" />
          </span>
        ) : (
          <Preview name={name} preview={preview} loading={loading} />
        )}
      </span>
      <span className="flex min-w-0 flex-col px-8 py-6">
        {!named && <span className="truncate type-small text-fg">{name}</span>}
        <span className={cx("flex items-center gap-4 type-mono-xs", failed ? "text-failed-text" : "text-faint")}>
          <span className="min-w-0 truncate">{failed ? "couldn't load" : [!untyped && fileExtension(name), size].filter(Boolean).join(" · ")}</span>
          {action === "download" && !failed && <Icon name="download" size={11} className="ml-auto shrink-0" />}
        </span>
      </span>
    </button>
  );
}
