import { useEffect, useId, useRef, useState, type CSSProperties, type MouseEvent, type PointerEvent } from "react";
import { cx } from "../../lib/cx";
import { DotField } from "../DotField/DotField";
import { fileExtension } from "../FileTypeTag/FileTypeTag";
import { IconButton } from "../IconButton/IconButton";
import { MenuItem } from "../MenuItem/MenuItem";
import { MoreMenu } from "../MoreMenu/MoreMenu";
import { GlassEdge, PictureLight } from "../PictureLight/PictureLight";
import { at, type FilePreviewPicture, type LookProps } from "./FilePreview";

/** The bar's narrowest, which a smaller picture's own light fills up to. */
const MIN_WIDTH = 440;
/** A picture with a longer edge has a small copy that long, so the copy doesn't tell its size. */
const SMALL_COPY = 400;

type Size = { width: number; height: number };

/**
 * A box the size of its file: a picture to its edges, whole, or a player or a note, over a bar of glass
 * with its name, what can be done with it and the files beside it. A picture lights the bar; its lower
 * edge is reflected there, so nothing of the picture itself fades.
 */
export function FittedPreview({
  name,
  meta,
  viewBar,
  children,
  picture,
  stage: _stage,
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
  style,
  ...rest
}: LookProps) {
  const panel = useId();
  const [own, setOwn] = useState(defaultDetailsOpen);
  const showing = details != null && (detailsOpen ?? own);
  const show = (open: boolean) => {
    if (detailsOpen === undefined) setOwn(open);
    onDetailsOpenChange?.(open);
  };
  const many = files !== undefined && files.length > 1;
  const current = at(files);

  // Measured as each copy loads. The last picture's size is kept until this one's is known, so the box doesn't jump.
  const id = `${current}/${name}`;
  const [measured, setMeasured] = useState<{ id: string; size: Size; exact: boolean }>();
  const size = measured?.size ?? { width: 960, height: 600 };
  const known = measured?.id === id && measured.exact;
  const capped = picture?.copyEdge !== undefined && Math.max(size.width, size.height) >= picture.copyEdge;
  const [zoomedId, setZoomedId] = useState<string>();
  const zoomed = zoomedId === id && known;
  const light = picture && (picture.placeholder ?? picture.src);

  const note = [picture && known && !capped && `${size.width} × ${size.height}`, meta].filter(Boolean);
  // A small copy is of a larger picture, how much larger is not known yet: most fill the window.
  const wide = measured?.id === id && !measured.exact ? "100vw" : `${size.width}px`;
  const vars = {
    "--fit-ratio": size.width / size.height,
    "--fit-picture": `min(${wide}, var(--fit-w), calc(var(--fit-h) * var(--fit-ratio)))`,
  } as CSSProperties;

  return (
    <div
      className={cx(
        "contents",
        // What a picture may take: the window less the bar, the strip, the arrows beside the box and the details.
        many ? "[--fit-h:calc(92dvh-120px)]" : "[--fit-h:calc(92dvh-64px)]",
        "[--fit-w:100vw]",
        many ? "min-[620px]:[--fit-w:calc(100vw-160px-var(--fit-details))]" : "min-[620px]:[--fit-w:calc(94vw-var(--fit-details))]",
        showing ? "[--fit-details:0px] min-[620px]:[--fit-details:300px]" : "[--fit-details:0px]",
      )}
      style={vars}
    >
      <div
        className={cx(
          "relative isolate flex w-full flex-col overflow-clip rounded-t-2xl surface-lifted shadow-dialog min-[620px]:max-w-[94vw] min-[620px]:rounded-2xl",
          picture ? "min-[620px]:w-(--box-w)" : "min-[620px]:w-max min-[620px]:min-w-[min(440px,94vw)]",
          className,
        )}
        style={{ "--box-w": `max(${MIN_WIDTH}px, calc(var(--fit-picture) + var(--fit-details)))`, ...style } as CSSProperties}
        {...rest}
      >
        <div className={cx("relative flex min-h-0", showing && "min-h-[min(420px,60dvh)]")}>
          {picture ? (
            <PictureStage
              key={id}
              name={name}
              picture={picture}
              size={size}
              known={known}
              capped={capped}
              zoomed={zoomed}
              onZoomedChange={(on) => setZoomedId(on ? id : undefined)}
              onMeasure={(next, exact) => setMeasured((last) => (last?.id === id && last.exact && !exact ? last : { id, size: next, exact }))}
            />
          ) : (
            <div
              role="region"
              aria-label={name}
              tabIndex={0}
              className="flex min-h-120 min-w-0 flex-auto flex-col items-center justify-center px-20 pt-24 pb-12 outline-none focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-live has-[>video]:p-0 [&>video]:max-h-(--fit-h) [&>video]:max-w-(--fit-w)"
            >
              {children}
            </div>
          )}
          {showing && (
            <aside id={panel} aria-label="Details" className="absolute inset-0 z-20 bg-panel min-[620px]:static min-[620px]:w-300 min-[620px]:shrink-0 min-[620px]:border-l min-[620px]:border-border">
              {/* As tall as the file beside it, scrolling past that. */}
              <div className="flex h-full flex-col gap-16 overflow-y-auto p-20 min-[620px]:h-0 min-[620px]:min-h-full">
                <div className="-mt-6 -mr-8 flex items-center justify-between">
                  <h3 className="type-ui-strong text-fg">Details</h3>
                  <IconButton variant="ghost" size="sm" icon="close" aria-label="Close details" onClick={() => show(false)} />
                </div>
                {details}
              </div>
            </aside>
          )}
        </div>
        <div className="relative pb-safe">
          {light ? (
            <>
              <PictureLight bar="under" pictures={[{ src: light }]} />
              <span aria-hidden className="pointer-events-none absolute inset-0 -z-10 picture-bar-shade" />
              {/* Beside the details the picture may not reach down to the bar. */}
              {!zoomed && !showing && (
                <span aria-hidden className="pointer-events-none absolute inset-x-0 top-0 -z-10 flex h-20 items-start justify-center overflow-hidden picture-reflection">
                  <img src={light} alt="" className="aspect-(--fit-ratio) w-(--fit-picture) max-w-none shrink-0 -scale-y-100" />
                </span>
              )}
            </>
          ) : (
            <PictureLight bar="under" />
          )}
          <div className="flex min-h-60 items-center gap-2 pr-10 pl-20 max-[619px]:pr-6 max-[619px]:pl-14">
            <div className="flex w-0 min-w-0 flex-1 flex-col pr-8">
              <h2 className="truncate type-body-strong text-fg" title={name}>
                {name}
              </h2>
              {note.length > 0 && (
                <p className="truncate type-mono-xs text-soft">
                  {note.map((n, i) => (
                    <span key={i}>
                      {i > 0 && " · "}
                      {n}
                    </span>
                  ))}
                </p>
              )}
              {many && (
                <p className="sr-only" aria-live="polite">
                  {`${name}, ${current.toLocaleString("en-US")} of ${Math.max(files.length, total ?? 0).toLocaleString("en-US")}`}
                </p>
              )}
            </div>
            {viewBar && <div className="flex shrink-0 items-center pr-4">{viewBar}</div>}
            {action && <div className="flex shrink-0 items-center pr-4">{action}</div>}
            {onReply && (
              <span className="flex max-[619px]:hidden">
                <IconButton variant="ghost" icon="reply" aria-label="Reply about this file" title="Reply about this file" onClick={onReply} className="text-soft" />
              </span>
            )}
            {onDownload && <IconButton variant="ghost" icon="download" aria-label="Download" title="Download" onClick={onDownload} className="text-soft" />}
            {(details != null || onOpenInTab || onReply) && (
              // With only a reply to offer, it has its own button where there is room.
              <span className={cx("flex", details == null && !onOpenInTab && "min-[620px]:hidden")}>
                <MoreMenu label="More" buttonClassName="text-soft">
                  {onReply && <MenuItem icon="reply" label="Reply about this file" className="min-[620px]:hidden" onClick={onReply} />}
                  {details != null && <MenuItem icon="info" label={showing ? "Hide details" : "Details"} onClick={() => show(!showing)} />}
                  {onOpenInTab && <MenuItem icon="arrow-up-right" label="Open in new tab" onClick={onOpenInTab} />}
                </MoreMenu>
              </span>
            )}
            <IconButton variant="ghost" icon="close" aria-label="Close preview" title="Close" onClick={onClose} className="text-soft" />
          </div>
          {many && <Strip files={files} />}
        </div>
        <GlassEdge className="z-30 rounded-t-2xl min-[620px]:rounded-2xl" />
      </div>
      {/* Beside the box, so they never cover a picture. A phone has the strip. */}
      {onPrevious && <StepButton to="previous" onClick={onPrevious} />}
      {onNext && <StepButton to="next" onClick={onNext} />}
    </div>
  );
}

function StepButton({ to, onClick }: { to: "previous" | "next"; onClick: () => void }) {
  const back = to === "previous";
  return (
    <span className={cx("fixed top-1/2 z-10 flex -translate-y-1/2 rounded-pill surface-lifted shadow-lift max-[619px]:hidden", back ? "left-20" : "right-20")}>
      <IconButton variant="ghost" icon={back ? "chevron-left" : "chevron-right"} aria-label={back ? "Previous file" : "Next file"} title={back ? "Previous file" : "Next file"} onClick={onClick} className="rounded-pill! text-soft" />
    </span>
  );
}

type StageProps = {
  name: string;
  picture: FilePreviewPicture;
  size: Size;
  known: boolean;
  capped: boolean;
  zoomed: boolean;
  onZoomedChange: (zoomed: boolean) => void;
  onMeasure: (size: Size, exact: boolean) => void;
};

function PictureStage({ name, picture, size, known, capped, zoomed, onZoomedChange, onMeasure }: StageProps) {
  const fitted = useRef<HTMLDivElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const [drawn, setDrawn] = useState(0);
  // Where on the picture it was pressed: the zoom keeps that point in the middle.
  const aim = useRef({ x: 0.5, y: 0.5 });
  const scale = known && drawn > 0 ? drawn / size.width : 1;
  const zooms = zoomed || scale < 0.98;
  const light = picture.placeholder ?? picture.src;

  useEffect(() => {
    const el = fitted.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const seen = new ResizeObserver(([entry]) => setDrawn(entry.contentRect.width));
    seen.observe(el);
    return () => seen.disconnect();
  }, []);

  useEffect(() => {
    const el = scroller.current;
    if (!zoomed || !el) return;
    el.scrollLeft = aim.current.x * size.width - el.clientWidth / 2;
    el.scrollTop = aim.current.y * size.height - el.clientHeight / 2;
  }, [zoomed, size.width, size.height]);

  const measure = (img: HTMLImageElement, full: boolean) => {
    const { naturalWidth: width, naturalHeight: height } = img;
    if (width && height) onMeasure({ width, height }, full || Math.max(width, height) < SMALL_COPY);
  };
  const zoomAt = (e: MouseEvent<HTMLElement>) => {
    if (!zooms) return;
    const box = e.currentTarget.getBoundingClientRect();
    aim.current = { x: (e.clientX - box.left) / box.width, y: (e.clientY - box.top) / box.height };
    onZoomedChange(true);
  };

  return (
    <div className={cx("relative isolate flex min-w-0 flex-auto items-center justify-center overflow-clip bg-surface", zoomed && "[&>[data-fitted]]:invisible")}>
      {light && <img src={light} alt="" aria-hidden className="pointer-events-none absolute -inset-48 -z-10 size-[calc(100%+96px)] max-w-none object-cover picture-beside" />}
      <div
        ref={fitted}
        data-fitted
        role="img"
        aria-label={name}
        aria-busy={!picture.src || undefined}
        className={cx("relative aspect-(--fit-ratio) w-(--fit-picture) shrink-0 overflow-clip", zooms && "cursor-zoom-in")}
        onClick={zoomAt}
      >
        {!light && <DotField label={`Loading ${name}`} />}
        {picture.placeholder && (
          <img src={picture.placeholder} alt="" className={cx("absolute inset-0 size-full object-contain transition-opacity duration-[var(--vz-duration-slow)] motion-reduce:transition-none", known && picture.src ? "opacity-0" : "scale-105 picture-soft")} onLoad={(e) => measure(e.currentTarget, false)} />
        )}
        {picture.src && (
          <img src={picture.src} alt="" className={cx("absolute inset-0 size-full object-contain transition-opacity duration-[var(--vz-duration-base)] motion-reduce:transition-none", picture.placeholder && !known && "opacity-0")} onLoad={(e) => measure(e.currentTarget, true)} />
        )}
      </div>
      {zoomed && picture.src && <Zoomed ref={scroller} name={name} src={picture.src} size={size} onClose={() => onZoomedChange(false)} />}
      {zooms && (
        <button
          type="button"
          aria-pressed={zoomed}
          aria-label="Actual size"
          title={zoomed ? "Fit to the window" : "Actual size"}
          onClick={() => {
            aim.current = { x: 0.5, y: 0.5 };
            onZoomedChange(!zoomed);
          }}
          className="absolute right-12 bottom-12 z-10 rounded-pill surface-veil px-12 py-6 type-mono-xs tabular-nums text-fg outline-none focus-visible:outline-2 focus-visible:outline-live"
        >
          {capped ? (zoomed ? "Fit" : "Zoom in") : zoomed ? "100%" : `${Math.max(1, Math.round(scale * 100))}%`}
        </button>
      )}
    </div>
  );
}

/** The picture at its own size: dragged with a mouse, scrolled any other way. A press without a drag goes back. */
function Zoomed({ ref, name, src, size, onClose }: { ref: React.RefObject<HTMLDivElement | null>; name: string; src: string; size: Size; onClose: () => void }) {
  const from = useRef<{ x: number; y: number; left: number; top: number } | null>(null);
  const moved = useRef(false);
  const down = (e: PointerEvent<HTMLDivElement>) => {
    moved.current = false;
    if (e.pointerType !== "mouse" || e.button !== 0) return;
    const el = e.currentTarget;
    from.current = { x: e.clientX, y: e.clientY, left: el.scrollLeft, top: el.scrollTop };
    el.setPointerCapture?.(e.pointerId);
  };
  const move = (e: PointerEvent<HTMLDivElement>) => {
    const start = from.current;
    if (!start) return;
    const [x, y] = [e.clientX - start.x, e.clientY - start.y];
    if (Math.abs(x) + Math.abs(y) > 4) moved.current = true;
    e.currentTarget.scrollLeft = start.left - x;
    e.currentTarget.scrollTop = start.top - y;
  };
  const up = () => (from.current = null);
  return (
    <div
      ref={ref}
      role="region"
      aria-label={`${name} at its actual size`}
      data-zoomed
      tabIndex={0}
      onPointerDown={down}
      onPointerMove={move}
      onPointerUp={up}
      onPointerCancel={up}
      onClick={() => !moved.current && onClose()}
      className="absolute inset-0 flex cursor-grab touch-pan-x touch-pan-y overflow-auto overscroll-contain bg-surface outline-none [scrollbar-width:none] active:cursor-grabbing focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-live [&::-webkit-scrollbar]:hidden"
    >
      <img src={src} alt="" draggable={false} className="m-auto max-w-none shrink-0" style={{ width: size.width, height: size.height }} />
    </div>
  );
}

type StripFile = NonNullable<LookProps["files"]>[number];

/** Every file beside this one, by its picture or its type. The arrow keys move along it, through whoever holds the preview. */
function Strip({ files }: { files: StripFile[] }) {
  const row = useRef<HTMLDivElement>(null);
  const current = files.findIndex((f) => f.current);
  useEffect(() => {
    const el = row.current;
    const tile = el?.children[current] as HTMLElement | undefined;
    if (!el || !tile) return;
    el.scrollLeft = tile.offsetLeft - (el.clientWidth - tile.offsetWidth) / 2;
    if (el.contains(document.activeElement)) tile.focus({ preventScroll: true });
  }, [current]);
  return (
    <div ref={row} role="group" aria-label="Files" className="relative flex gap-6 overflow-x-auto px-20 pt-4 pb-16 [scrollbar-width:none] max-[619px]:px-14 [&::-webkit-scrollbar]:hidden">
      {files.map((f, i) => (
        // One stop for Tab, however many files there are.
        <Tile key={i} file={f} tabIndex={i === Math.max(0, current) ? 0 : -1} />
      ))}
    </div>
  );
}

function Tile({ file, tabIndex }: { file: StripFile; tabIndex: number }) {
  const ref = useRef<HTMLButtonElement>(null);
  const near = useRef(file.onNear);
  near.current = file.onNear;
  const wants = !file.src && !!file.onNear;
  useEffect(() => {
    if (!wants || !ref.current) return;
    if (typeof IntersectionObserver === "undefined") return near.current?.();
    const seen = new IntersectionObserver((entries) => {
      if (!entries.some((e) => e.isIntersecting)) return;
      seen.disconnect();
      near.current?.();
    });
    seen.observe(ref.current);
    return () => seen.disconnect();
  }, [wants]);
  return (
    <button
      ref={ref}
      type="button"
      tabIndex={tabIndex}
      aria-current={file.current || undefined}
      aria-label={file.name}
      title={file.name}
      onClick={file.onSelect}
      className={cx(
        "relative flex h-38 w-52 shrink-0 items-center justify-center overflow-hidden rounded-md bg-surface outline-offset-2 transition-opacity duration-[var(--vz-duration-fast)] focus-visible:outline-2 focus-visible:outline-live max-[619px]:h-44 max-[619px]:w-56",
        file.current ? "outline-2 outline-fg" : "opacity-70 hover:opacity-100 focus-visible:opacity-100",
      )}
    >
      {file.src ? <img src={file.src} alt="" className="size-full object-cover" /> : <span className="type-label text-muted">{fileExtension(file.name)}</span>}
      <span aria-hidden className="absolute inset-0 rounded-md border border-fg/15" />
    </button>
  );
}
