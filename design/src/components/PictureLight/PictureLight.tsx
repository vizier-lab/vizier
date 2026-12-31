import { cx } from "../../lib/cx";

export type PictureLightProps = {
  /** The bar this is in is under its picture, or above it. */
  bar: "under" | "above";
  /** What is beside the bar, left to right, each with its share of the width. None: only the dots. */
  pictures?: { src: string; share?: number }[];
  /** Off on a small card. */
  dots?: boolean;
};

/**
 * What lights a bar beside a picture (X142), as an agent's face lights its portrait: the picture itself,
 * blurred, and the dots spreading from a far corner. Color comes only from what is shown: a page that
 * can't be read, a document or a recording gives none. Goes in something `relative isolate
 * overflow-hidden`, under everything else in it; under a picture, that should reach up behind the part
 * of it that melts (`picture-melt`), and above one down behind it (`picture-melt-top`).
 */
export function PictureLight({ bar, pictures = [], dots = true }: PictureLightProps) {
  const under = bar === "under";
  return (
    <span aria-hidden className="pointer-events-none absolute inset-0 -z-10 overflow-hidden">
      {pictures.length > 0 && (
        // Above, it is flipped: what lights the bar is the top of the page, right below it.
        <span className={cx("absolute -inset-x-20 flex spill-light", under ? "-top-10 -bottom-20" : "-bottom-32 h-160 -scale-y-100")}>
          {pictures.map((p, i) => (
            <img key={i} src={p.src} alt="" className={cx("h-full min-w-0 basis-0 object-cover", under ? "object-bottom" : "object-top")} style={{ flexGrow: p.share ?? 1 }} />
          ))}
        </span>
      )}
      {pictures.length > 0 && <span className={cx("absolute inset-0", under ? "spill-shade" : "spill-shade-above")} />}
      {dots && <span className={cx("absolute inset-0 corner-dots", under ? "corner-dots-under" : "corner-dots-above")} />}
    </span>
  );
}

/** The bright edge of glass, over everything in a card. */
export const GlassEdge = ({ className }: { className?: string }) => <span aria-hidden className={cx("pointer-events-none absolute inset-0 portrait-edge", className)} />;
