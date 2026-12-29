import { useState, type HTMLAttributes, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { Button } from "../Button/Button";
import { DotLoader } from "../DotLoader/DotLoader";
import type { FileCardPreview } from "../FileCard/FileCard";
import { fileExtension } from "../FileTypeTag/FileTypeTag";
import { IconButton } from "../IconButton/IconButton";
import { GlassEdge, PictureLight } from "../PictureLight/PictureLight";

/**
 * A file in a message, a person's or the agent's (D72): lifted off the page, so it never reads as the small
 * cards of work in progress. One file shows as itself; several share one card.
 */
export function Delivery({ className, children, ...rest }: HTMLAttributes<HTMLDivElement>) {
  return (
    <div
      className={cx("flex w-full max-w-520 min-w-0 flex-col overflow-hidden rounded-xl border border-border-strong surface-lifted shadow-lift", className)}
      {...rest}
    >
      {children}
    </div>
  );
}

export type DeliveryFooterProps = {
  /** The file's name, or "3 pictures". */
  name: string;
  /** "PNG · 1.2 MB". */
  meta?: string;
  /** Starts a message about this file. */
  onReply?: () => void;
  /** Left out, no download button. */
  onDownload?: () => void;
  downloadLabel?: string;
  /** On a picture's glass: the name over the rest, as on a portrait. */
  glass?: boolean;
};

/** The line every delivery ends with: what it is, and the download. */
export function DeliveryFooter({ name, meta, onReply, onDownload, downloadLabel, glass }: DeliveryFooterProps) {
  return (
    <div className={cx("flex min-w-0", glass ? "items-end gap-12 pt-6 pr-10 pb-12 pl-16" : "items-center gap-8 border-t border-border py-8 pr-10 pl-14")}>
      <span className={cx("flex min-w-0", glass ? "flex-col gap-2" : "items-center gap-8")}>
        <span className={cx("min-w-0 truncate text-fg", glass ? "type-body-strong" : "type-ui-medium")} title={name}>
          {name}
        </span>
        {meta && <span className={cx("shrink-0 type-mono-xs", glass ? "text-soft" : "text-faint")}>{meta}</span>}
      </span>
      <span className="ml-auto flex shrink-0 gap-2">
        {onReply && <IconButton icon="reply" size="sm" variant="ghost" aria-label={`Reply about ${name}`} title="Reply about this file" onClick={onReply} />}
        {onDownload && <IconButton icon="download" size="sm" variant="ghost" aria-label={downloadLabel ?? `Download ${name}`} onClick={onDownload} />}
      </span>
    </div>
  );
}

function Sheet({ name, preview, loading }: { name: string; preview?: FileCardPreview; loading?: boolean }) {
  if (loading)
    return (
      <span className="flex size-full items-center justify-center">
        <DotLoader tone="muted" label={`Loading ${name}`} />
      </span>
    );
  if (preview?.kind === "image") return <img src={preview.src} alt={preview.alt ?? ""} className="size-full object-cover object-top" />;
  const lines = preview?.kind === "table" ? preview.rows.slice(0, 10).map((r) => r.join(", ")) : preview?.kind === "lines" ? preview.text.split("\n").slice(0, 12) : null;
  if (lines)
    return (
      <span className="block size-full overflow-hidden rounded-t-md border border-b-0 border-border bg-panel px-10 py-8 text-left whitespace-pre type-mono-xs text-muted fade-bottom">
        {lines.join("\n")}
      </span>
    );
  return (
    <span className="flex size-full flex-col items-center justify-center gap-8 text-faint">
      <Icon name="file" size={22} tone="faint" />
      <span className="type-mono-sm-medium tracking-wide text-soft">{fileExtension(name)}</span>
    </span>
  );
}

export type DeliveryDocumentProps = {
  name: string;
  /** "212 KB". */
  size?: string;
  /** What it draws of the file. Left out, its type stands in, and Download is the main action. */
  preview?: FileCardPreview;
  loading?: boolean;
  /** The file can't be reached. */
  failed?: boolean;
  /** Left out, the file is downloaded rather than opened. */
  onOpen?: () => void;
  /** Starts a message about this file. */
  onReply?: () => void;
  onDownload?: () => void;
} & Omit<HTMLAttributes<HTMLDivElement>, "children">;

/** One document, or any single file that isn't a picture, a video or a recording. */
export function DeliveryDocument({ name, size, preview, loading, failed, onOpen, onReply, onDownload, className, ...rest }: DeliveryDocumentProps) {
  const opens = !!onOpen && !failed;
  const meta = failed ? "couldn't load" : [fileExtension(name), size].filter(Boolean).join(" · ");
  return (
    <Delivery className={cx("sm:flex-row", className)} {...rest}>
      <button
        type="button"
        tabIndex={-1}
        aria-hidden
        onClick={opens ? onOpen : onDownload}
        disabled={failed}
        className={cx(
          "h-120 shrink-0 overflow-hidden border-b border-border bg-surface sm:h-auto sm:min-h-140 sm:w-200 sm:border-r sm:border-b-0",
          preview?.kind === "image" ? "" : "px-14 pt-14",
          failed && "flex items-center justify-center",
        )}
      >
        {failed ? <Icon name="alert" size={18} tone="failed" /> : <Sheet name={name} preview={preview} loading={loading} />}
      </button>
      <div className="flex min-w-0 flex-1 flex-col gap-4 px-16 pt-14 pb-14">
        <span className={cx("type-mono-xs uppercase", failed ? "text-failed-text" : "text-faint")}>{meta}</span>
        <span className="type-body-strong text-fg [overflow-wrap:anywhere]">{name}</span>
        {!preview && !loading && !failed && !onOpen && <span className="type-small text-muted">Nothing to preview</span>}
        {!failed && (
          <span className="mt-auto flex gap-6 pt-12">
            {opens ? (
              <>
                <Button size="sm" variant="primary" onClick={onOpen}>
                  Open
                </Button>
                {onDownload && <IconButton icon="download" size="sm" aria-label={`Download ${name}`} onClick={onDownload} />}
              </>
            ) : (
              onDownload && (
                <Button size="sm" variant="primary" icon="download" onClick={onDownload}>
                  Download
                </Button>
              )
            )}
            {onReply && <IconButton icon="reply" size="sm" variant="ghost" aria-label={`Reply about ${name}`} title="Reply about this file" onClick={onReply} />}
          </span>
        )}
      </div>
    </Delivery>
  );
}

export type DeliveryPicture = { src?: string; name: string; alt?: string; loading?: boolean };

export type DeliveryPicturesProps = {
  pictures: DeliveryPicture[];
  onOpen: (index: number) => void;
  /** "PNG · 1.2 MB" for one picture; for several, what they are together. */
  meta?: string;
  /** Starts a message about this file. */
  onReply?: () => void;
  onDownload?: () => void;
} & Omit<HTMLAttributes<HTMLDivElement>, "children">;

const GRID: Record<number, string> = {
  1: "grid-cols-1",
  2: "h-240 grid-cols-2",
  3: "h-260 grid-cols-3 grid-rows-2",
  4: "h-280 grid-cols-2 grid-rows-2",
};

/** One to four pictures in one card; past four, the fourth counts the rest. Opening one browses them all. */
export function DeliveryPictures({ pictures, onOpen, meta, onReply, onDownload, className, ...rest }: DeliveryPicturesProps) {
  const shown = pictures.slice(0, 4);
  const extra = pictures.length - shown.length;
  const one = pictures.length === 1;
  // The ones along the bottom edge, which touch the footer.
  const bottom = shown.length === 3 ? [{ ...shown[0], share: 2 }, shown[2]] : shown.slice(-2);
  const lights = bottom.flatMap((p) => (p.src && !p.loading ? [{ src: p.src, share: "share" in p ? (p.share as number) : 1 }] : []));
  return (
    <div className={cx("relative isolate flex w-full max-w-520 min-w-0 flex-col overflow-hidden rounded-xl surface-glass", className)} {...rest}>
      <span className="absolute inset-x-0 bottom-0 -z-10 h-160">
        <PictureLight bar="under" pictures={lights} />
      </span>
      <div className={cx("grid gap-2", lights.length > 0 && "picture-melt", GRID[shown.length])}>
        {shown.map((p, i) => (
          <button
            key={i}
            type="button"
            aria-label={extra > 0 && i === 3 ? `Open ${p.name} and ${extra} more` : `Open ${p.name}`}
            onClick={() => onOpen(i)}
            data-picture={p.src && !p.loading && !(extra > 0 && i === 3) ? "beside" : undefined}
            data-picture-name={p.name}
            data-picture-meta={one ? meta : fileExtension(p.name)}
            className={cx("relative overflow-hidden bg-surface", shown.length === 3 && i === 0 && "col-span-2 row-span-2", one && "max-h-360")}
          >
            {p.loading || !p.src ? (
              <span className={cx("flex size-full items-center justify-center", one && "h-240")}>
                {p.loading ? <DotLoader tone="muted" label={`Loading ${p.name}`} /> : <Icon name="image" size={20} tone="faint" />}
              </span>
            ) : (
              <img src={p.src} alt={p.alt ?? ""} data-picture-src className={cx("size-full object-cover", one ? "max-h-360 object-top" : "object-center")} />
            )}
            {extra > 0 && i === 3 && (
              <span className="absolute inset-0 flex items-center justify-center bg-ground/60 type-heading text-fg">+{extra}</span>
            )}
          </button>
        ))}
      </div>
      <DeliveryFooter
        name={one ? pictures[0].name : `${pictures.length} pictures`}
        meta={meta}
        onReply={one ? onReply : undefined}
        onDownload={onDownload}
        downloadLabel={one ? undefined : "Download all"}
        glass
      />
      <GlassEdge className="rounded-xl" />
    </div>
  );
}

export type DeliveryVideoProps = {
  name: string;
  meta?: string;
  poster?: string;
  /** "0:42". */
  duration?: string;
  /** Pressing play: the caller swaps in its `<video>` as `playing`. */
  onPlay: () => void;
  /** The caller's `<video>`, once it plays. */
  playing?: ReactNode;
  /** Starts a message about this file. */
  onReply?: () => void;
  onDownload?: () => void;
} & Omit<HTMLAttributes<HTMLDivElement>, "children">;

/** A video, playing in place. */
export function DeliveryVideo({ name, meta, poster, duration, onPlay, playing, onReply, onDownload, className, ...rest }: DeliveryVideoProps) {
  return (
    <Delivery className={className} {...rest}>
      {playing ?? (
        <button type="button" aria-label={`Play ${name}`} onClick={onPlay} className="relative flex aspect-video w-full items-center justify-center overflow-hidden bg-surface">
          {poster && <img src={poster} alt="" className="absolute inset-0 size-full object-cover" />}
          <span className="relative flex size-48 items-center justify-center rounded-pill bg-ground/80 text-fg">
            <Icon name="play" size={18} />
          </span>
          {duration && <span className="absolute right-10 bottom-10 rounded-xs bg-ground/80 px-6 py-4 type-mono-xs text-fg">{duration}</span>}
        </button>
      )}
      <DeliveryFooter name={name} meta={meta} onReply={onReply} onDownload={onDownload} />
    </Delivery>
  );
}

export type DeliveryRowProps = {
  name: string;
  meta?: string;
  /** The small picture on the left. */
  thumb?: FileCardPreview | { kind: "video"; src?: string };
  loading?: boolean;
  failed?: boolean;
  onOpen?: () => void;
  /** Starts a message about this file. */
  onReply?: () => void;
  onDownload?: () => void;
};

function Thumb({ name, thumb, loading }: Pick<DeliveryRowProps, "name" | "thumb" | "loading">) {
  const frame = "relative h-42 w-56 shrink-0 overflow-hidden rounded-sm border border-border bg-surface";
  const box = cx(frame, "flex items-center justify-center");
  if (loading)
    return (
      <span className={box}>
        <DotLoader tone="muted" label={`Loading ${name}`} />
      </span>
    );
  if (thumb?.kind === "image") return <img src={thumb.src} alt="" data-picture-src className={cx(box, "object-cover")} />;
  if (thumb?.kind === "video")
    return (
      <span className={box}>
        {thumb.src && <img src={thumb.src} alt="" className="absolute inset-0 size-full object-cover" />}
        <span className="relative flex size-20 items-center justify-center rounded-pill bg-ground/80 text-fg">
          <Icon name="play" size={10} />
        </span>
      </span>
    );
  if (thumb?.kind === "lines" || thumb?.kind === "table")
    return (
      <span aria-hidden className={cx(frame, "block px-4 py-2 type-mono-xs text-muted")}>
        <span className="block origin-top-left scale-50 whitespace-pre">
          {(thumb.kind === "table" ? thumb.rows.map((r) => r.join(", ")) : thumb.text.split("\n")).slice(0, 6).join("\n")}
        </span>
      </span>
    );
  return <span className={cx(box, "type-mono-xs text-faint")}>{fileExtension(name)}</span>;
}

/** One file in a bundle. */
export function DeliveryRow({ name, meta, thumb, loading, failed, onOpen, onReply, onDownload }: DeliveryRowProps) {
  const body = (
    <>
      <Thumb name={name} thumb={thumb} loading={loading} />
      <span className="flex min-w-0 flex-1 flex-col gap-4 text-left">
        <span className="truncate type-ui-medium text-fg">{name}</span>
        <span className={cx("truncate type-mono-xs", failed ? "text-failed-text" : "text-faint")}>{failed ? "couldn't load" : (meta ?? fileExtension(name))}</span>
      </span>
    </>
  );
  return (
    <li className="flex min-w-0 items-center gap-4 border-b border-border py-6 pr-10 pl-8 last:border-b-0">
      {onOpen && !failed ? (
        <button
          type="button"
          aria-label={`Open ${name}`}
          onClick={onOpen}
          data-picture={thumb?.kind === "image" ? "over" : undefined}
          data-picture-name={name}
          data-picture-meta={meta ?? fileExtension(name)}
          className="-my-2 flex min-w-0 flex-1 items-center gap-12 rounded-md py-2 hover:bg-surface"
        >
          {body}
        </button>
      ) : (
        <span className="flex min-w-0 flex-1 items-center gap-12">{body}</span>
      )}
      {onReply && !failed && <IconButton icon="reply" size="sm" variant="ghost" aria-label={`Reply about ${name}`} title="Reply about this file" onClick={onReply} className="shrink-0" />}
      {onDownload && !failed && <IconButton icon="download" size="sm" variant="ghost" aria-label={`Download ${name}`} onClick={onDownload} className="shrink-0" />}
    </li>
  );
}

export type DeliveryBundleProps = {
  /** The rows, one `DeliveryRow` per file. */
  children: ReactNode[];
  /** "6 files". */
  label: string;
  /** "11.8 MB". */
  meta?: string;
  onDownloadAll?: () => void;
  /** Rows shown before "and N more files". */
  limit?: number;
} & Omit<HTMLAttributes<HTMLDivElement>, "children">;

/** Several files of mixed kinds, or many: one card, a row each. Past `limit`, the rest open in place. */
export function DeliveryBundle({ children, label, meta, onDownloadAll, limit = 4, className, ...rest }: DeliveryBundleProps) {
  const [all, setAll] = useState(false);
  const rows = all ? children : children.slice(0, limit);
  const hidden = children.length - rows.length;
  return (
    <Delivery className={className} {...rest}>
      <div className="flex min-w-0 items-center gap-8 border-b border-border py-8 pr-10 pl-14">
        <span className="type-ui-strong text-fg">{label}</span>
        {meta && <span className="type-mono-xs text-faint">{meta}</span>}
        {onDownloadAll && (
          <Button size="sm" variant="secondary" icon="download" onClick={onDownloadAll} className="ml-auto">
            Download all
          </Button>
        )}
      </div>
      <ul className="flex flex-col">{rows}</ul>
      {hidden > 0 && (
        <button type="button" onClick={() => setAll(true)} className="border-t border-border px-14 py-8 text-left type-small text-muted hover:bg-surface hover:text-fg">
          and {hidden} more {hidden === 1 ? "file" : "files"}
        </button>
      )}
    </Delivery>
  );
}
