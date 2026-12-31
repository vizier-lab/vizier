import { useRef, useState, type HTMLAttributes, type ReactNode } from "react";
import { cx } from "../../lib/cx";
import { DropField } from "./DropField";

export type DropZoneProps = {
  /** Left out when the parent takes the drop itself (`cover`). */
  onFiles?: (files: File[]) => void;
  /**
   * Inline: a dashed strip with "browse". Overlay: fills its (relative) parent while dragging.
   * Cover: the same over a whole panel. Both are a field of dots, lit where the files are held.
   */
  look?: "inline" | "overlay" | "cover";
  /** Overlay and cover: show it (the parent tracks drag-enter/leave). */
  active?: boolean;
  accept?: string;
  multiple?: boolean;
  children?: ReactNode;
  /** Overlay and cover: the dots alone, where a card beside the pointer says what letting go does. */
  wordless?: boolean;
  /** What can be dropped ("Files, images and audio"), under the words. */
  hint?: ReactNode;
} & Omit<HTMLAttributes<HTMLDivElement>, "onDrop">;

/** Where files are dropped (X19). */
export function DropZone({ onFiles, look = "inline", active, accept, multiple = true, wordless, children, hint, className, ...rest }: DropZoneProps) {
  const input = useRef<HTMLInputElement>(null);
  const [over, setOver] = useState(false);
  const handlers = {
    onDragOver: (e: React.DragEvent) => {
      e.preventDefault();
      setOver(true);
    },
    onDragLeave: () => setOver(false),
    onDrop: (e: React.DragEvent) => {
      e.preventDefault();
      setOver(false);
      onFiles?.(Array.from(e.dataTransfer.files));
    },
  };
  if (look !== "inline") {
    const cover = look === "cover";
    if (!active) return null;
    return (
      <div
        className={cx(
          "absolute inset-0 flex items-center justify-center overflow-hidden bg-ground/95",
          cover ? "z-30" : "z-20 rounded-xl border border-dashed border-border-hover",
          className,
        )}
        {...handlers}
        {...rest}
      >
        <DropField />
        {!wordless && (
          <div className="pointer-events-none relative rounded-md bg-ground px-16 py-8 text-center">
            <p className="type-body-medium text-fg">{children ?? "Drop to attach"}</p>
            {hint && <p className="type-small text-faint">{hint}</p>}
          </div>
        )}
      </div>
    );
  }
  return (
    <div
      data-takes-files
      className={cx(
        "flex items-center justify-center rounded-md border border-dashed px-10 py-14 text-center",
        over ? "border-live bg-surface" : "border-border-strong",
        className,
      )}
      {...handlers}
      {...rest}
    >
      <p className="type-small text-faint">
        {children ?? "Drop files here, or"}{" "}
        <button type="button" onClick={() => input.current?.click()} className="rounded-xs text-fg underline-offset-2 hover:underline">
          browse
        </button>
        {hint && <span className="block">{hint}</span>}
      </p>
      <input
        ref={input}
        type="file"
        accept={accept}
        multiple={multiple}
        className="hidden"
        onChange={(e) => e.target.files && onFiles?.(Array.from(e.target.files))}
      />
    </div>
  );
}
