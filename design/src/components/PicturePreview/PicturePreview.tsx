import type { HTMLAttributes, ReactNode } from "react";
import { cx } from "../../lib/cx";
import { useHoverCard } from "../../lib/useHoverCard";
import { GlassEdge, PictureLight } from "../PictureLight/PictureLight";

/** The largest a preview draws its picture, and the height of its bar. */
const MAX = { width: 360, height: 320 };
const BAR = 56;
/** Under this the bar has no room for a name. */
const MIN_WIDTH = 160;
/** How long the pointer rests on a card first. */
export const PREVIEW_REST = 400;
const GAP = 10;
const MARGIN = 8;

export type PicturePreviewProps = {
  src: string;
  name: string;
  /** "PNG · 1.2 MB". */
  meta?: string;
  /** How large the picture is drawn, in px. */
  width: number;
  height: number;
} & HTMLAttributes<HTMLDivElement>;

/** A whole picture, for a card that only has room for part of it (X144). */
export function PicturePreview({ src, name, meta, width, height, className, style, ...rest }: PicturePreviewProps) {
  return (
    <div className={cx("relative isolate overflow-hidden rounded-xl surface-glass", className)} style={{ ...style, width: Math.max(width, MIN_WIDTH) }} {...rest}>
      <span className="absolute inset-x-0 bottom-0 -z-10 h-120">
        <PictureLight bar="under" pictures={[{ src }]} />
      </span>
      <img src={src} alt="" className="block w-full object-contain picture-melt [--picture-melt:var(--vz-space-24)]" style={{ height }} />
      <div className="flex h-56 flex-col justify-end gap-2 px-14 pb-10">
        <span className="truncate type-ui-medium text-fg">{name}</span>
        {meta && <span className="truncate type-mono-xs text-soft">{meta}</span>}
      </div>
      <GlassEdge className="rounded-xl" />
    </div>
  );
}

const cardAt = (target: EventTarget | null) => (target instanceof Element ? target.closest<HTMLElement>("[data-picture]") : null);

/** The picture a card drew, and the size its preview takes: never larger than it is. Nothing when the card already shows it all. */
function pictureOf(card: HTMLElement) {
  const img = card.querySelector<HTMLImageElement>("img[data-picture-src]");
  if (!img?.complete || !img.naturalWidth || !img.naturalHeight) return null;
  const { naturalWidth: w, naturalHeight: h } = img;
  if (w <= img.clientWidth && h <= img.clientHeight) return null;
  const scale = Math.min(1, MAX.width / w, MAX.height / h);
  const width = Math.round(w * scale);
  // Drawn whole and at least as large already.
  const whole = Math.abs((img.clientWidth / img.clientHeight) * (h / w) - 1) < 0.02;
  if (whole && img.clientWidth >= width) return null;
  return { src: img.currentSrc || img.src, width, height: Math.round(h * scale) };
}

/** Over a card in a row, so the next one stays in reach; beside one in a gallery. */
function place(card: HTMLElement) {
  const picture = pictureOf(card);
  if (!picture) return null;
  const at = card.getBoundingClientRect();
  const width = Math.max(picture.width, MIN_WIDTH);
  const height = picture.height + BAR;
  const within = (v: number, size: number, room: number) => Math.max(MARGIN, Math.min(v, room - size - MARGIN));
  if (card.dataset.picture === "beside") {
    const right = at.right + GAP;
    return {
      left: within(right + width + MARGIN <= window.innerWidth ? right : at.left - GAP - width, width, window.innerWidth),
      top: within(at.top + (at.height - height) / 2, height, window.innerHeight),
    };
  }
  const over = at.top - GAP - height;
  return {
    left: within(at.left + (at.width - width) / 2, width, window.innerWidth),
    top: within(over >= MARGIN ? over : at.bottom + GAP, height, window.innerHeight),
  };
}

/**
 * Shows the whole picture of anything below this marked `data-picture` (a file's card, a picture handed
 * over, one waiting in the message box) once the pointer rests on it, or the keyboard
 * reaches it. The mark is where it goes, `over` or `beside`, with `data-picture-name` and
 * `data-picture-meta` for its words. It draws what the card already loaded, so it asks for nothing. Pressing the card still
 * opens the file.
 */
export function PicturePreviews({ children }: { children: ReactNode }) {
  const preview = useHoverCard({
    find: cardAt,
    focusable: "[data-picture]",
    rest: () => PREVIEW_REST,
    place,
    card: (card) => {
      const picture = pictureOf(card);
      return picture && <PicturePreview {...picture} name={card.dataset.pictureName ?? ""} meta={card.dataset.pictureMeta} />;
    },
  });
  return (
    <>
      {children}
      {preview}
    </>
  );
}
