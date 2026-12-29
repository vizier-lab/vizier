import { useEffect, useRef, useState, type HTMLAttributes, type ReactNode, type RefObject } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { Button } from "../Button/Button";
import { Modal } from "../Dialog/Dialog";
import { DotField } from "../DotField/DotField";
import { IconButton } from "../IconButton/IconButton";
import { GlassEdge, PictureLight } from "../PictureLight/PictureLight";
import { keyInput, modifiers, mouseButton, pagePoint, viewSize, type PageInput } from "./pageInput";

/** `idle`: open, with nothing happening in it. */
export type BrowserCardState = "working" | "idle" | "waiting" | "driving";

export type BrowserCardProps = {
  state: BrowserCardState;
  /** "fares.example". */
  host: string;
  /** "/search?from=CGK", drawn quieter than the host. */
  path?: string;
  /** Shown from two tabs. */
  tabs?: number;
  /** Whether the page's sound is off. Left out, there is no sound button. */
  muted?: boolean;
  onToggleSound?: () => void;
  /** The latest picture of the page. Left out, the viewport waits for one. */
  frame?: { src: string; width: number; height: number };
  /** Where the agent last acted, in the page's own pixels. */
  target?: { x: number; y: number; w: number; h: number };
  /** What the agent is doing, worded like the activity trail. */
  caption?: ReactNode;
  /** While waiting: what the agent needs. */
  ask?: { title: ReactNode; detail?: ReactNode };
  /**
   * The browser is on another device, which this names: "MacBook Pro". There is no picture of the
   * page here and nothing to take over; what the agent asks can only be skipped.
   */
  elsewhere?: string;
  onTakeOver?: () => void;
  onDecline?: () => void;
  onHandBack?: () => void;
  onClose?: () => void;
  /** While driving: what the person does on the page, to replay in the browser. */
  onPageInput?: (input: PageInput) => void;
  /** While driving: back, forward or reload. */
  onNavigate?: (to: "back" | "forward" | "reload") => void;
  /** While driving: start in the larger view. */
  defaultExpanded?: boolean;
  /** How large the page is drawn, in device pixels, each time it changes: the picture can be sized to it. */
  onViewSize?: (size: { width: number; height: number }) => void;
} & Omit<HTMLAttributes<HTMLDivElement>, "title">;

const STATES: Record<BrowserCardState, { word: string; text: string; dot: string }> = {
  working: { word: "live", text: "text-fg", dot: "bg-live animate-dot-wave motion-reduce:animate-none" },
  idle: { word: "open", text: "text-soft", dot: "bg-faint" },
  waiting: { word: "paused", text: "text-soft", dot: "bg-faint" },
  driving: { word: "you", text: "text-fg", dot: "bg-ink" },
};

/** The size `ref` is drawn at, while it is on the page. */
function useBox(ref: RefObject<HTMLElement | null>, on: boolean): { width: number; height: number } | undefined {
  const [box, setBox] = useState<{ width: number; height: number }>();
  useEffect(() => {
    const element = ref.current;
    if (!on || !element || typeof ResizeObserver === "undefined") {
      setBox(undefined);
      return;
    }
    const observer = new ResizeObserver(([entry]) => {
      const { width, height } = entry.contentRect;
      setBox((last) => (last?.width === width && last?.height === height ? last : { width, height }));
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, [ref, on]);
  return box;
}

const percent = (part: number, whole: number) => `${Math.min(100, Math.max(0, (part / whole) * 100))}%`;

/** The agent's pointer over the page, with a ring where it acted. */
function Marker({ frame, target }: Required<Pick<BrowserCardProps, "frame" | "target">>) {
  const at = {
    left: percent(target.x + target.w / 2, frame.width),
    top: percent(target.y + target.h / 2, frame.height),
  };
  return (
    <span aria-hidden className="pointer-events-none absolute transition-[left,top] duration-500 motion-reduce:transition-none" style={at}>
      <span className="absolute -top-14 -left-14 size-28 animate-ping rounded-pill border-2 border-live motion-reduce:animate-none" />
      <svg viewBox="0 0 24 24" className="absolute size-18 fill-ink stroke-ground drop-shadow-sm" strokeWidth={1.5} strokeLinejoin="round">
        <path d="M3 2l15 9-6.5 1.5L8 19z" />
      </svg>
    </span>
  );
}

/**
 * The live page as the person drives it: pointer, wheel and keys go to the page, not the app.
 * `escape` leaves Escape to the surface around it (the larger view closes on it).
 */
function DrivenPage({
  frame,
  host,
  onPageInput,
  escape,
  autoFocus,
}: {
  frame: NonNullable<BrowserCardProps["frame"]>;
  host: string;
  onPageInput: (input: PageInput) => void;
  escape?: boolean;
  autoFocus?: boolean;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const at = (e: { clientX: number; clientY: number }) =>
    pagePoint({ x: e.clientX, y: e.clientY }, ref.current!.getBoundingClientRect(), frame);
  const mouse = (type: "down" | "up" | "move", e: React.PointerEvent) =>
    onPageInput({
      kind: "mouse",
      type,
      ...at(e),
      button: type === "move" ? "none" : mouseButton(e.button),
      buttons: e.buttons,
      clickCount: type === "move" ? 0 : Math.max(1, e.detail),
      modifiers: modifiers(e),
    });
  // React's wheel listener is passive, and the chat must not scroll under the page.
  useEffect(() => {
    const viewport = ref.current;
    if (!viewport) return;
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      onPageInput({ kind: "wheel", ...at(e), dx: e.deltaX, dy: e.deltaY, modifiers: modifiers(e) });
    };
    viewport.addEventListener("wheel", wheel, { passive: false });
    return () => viewport.removeEventListener("wheel", wheel);
  });
  useEffect(() => {
    if (autoFocus) ref.current?.focus({ preventScroll: true });
  }, [autoFocus]);
  const key = (type: "down" | "up", e: React.KeyboardEvent) => {
    if (e.nativeEvent.isComposing || (escape && e.key === "Escape")) return;
    e.preventDefault();
    onPageInput(keyInput(e, type));
  };
  return (
    <div
      ref={ref}
      tabIndex={0}
      role="application"
      aria-label={`The page at ${host}, under your control`}
      className="relative size-full cursor-default outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus"
      style={{ aspectRatio: `${frame.width} / ${frame.height}` }}
      onPointerDown={(e) => {
        e.preventDefault();
        e.currentTarget.focus({ preventScroll: true });
        e.currentTarget.setPointerCapture(e.pointerId);
        mouse("down", e);
      }}
      onPointerUp={(e) => mouse("up", e)}
      onPointerMove={(e) => mouse("move", e)}
      onContextMenu={(e) => e.preventDefault()}
      onKeyDown={(e) => key("down", e)}
      onKeyUp={(e) => key("up", e)}
      onCompositionEnd={(e) => e.data && onPageInput({ kind: "text", text: e.data })}
    >
      <img src={frame.src} alt="" draggable={false} className="pointer-events-none size-full select-none object-contain object-top" />
    </div>
  );
}

/** The page's sound, on or off. */
function SoundButton({ muted, onToggle }: { muted?: boolean; onToggle?: () => void }) {
  if (muted == null || !onToggle) return null;
  return <IconButton variant="ghost" size="sm" icon={muted ? "volume-x" : "volume-2"} aria-label={muted ? "Turn sound on" : "Mute"} onClick={onToggle} />;
}

function Address({ host, path, className }: { host: string; path?: string; className?: string }) {
  return (
    <span className={cx("min-w-0 flex-1 truncate type-mono-sm", className)} title={`${host}${path ?? ""}`}>
      <span className="text-fg">{host}</span>
      {path && <span className="text-soft">{path}</span>}
    </span>
  );
}

function TabCount({ tabs }: { tabs?: number }) {
  return tabs != null && tabs > 1 ? <span className="shrink-0 rounded-pill border border-border-strong px-8 type-mono-xs text-soft">{tabs} tabs</span> : null;
}

/** The bar over the page. */
const BAR = "relative isolate flex h-44 items-center overflow-hidden text-soft";

/** The bar while the person drives: history, the address, the size of the view, hand back. */
function DriveBar({
  host,
  path,
  src,
  tabs,
  muted,
  onToggleSound,
  expanded,
  onExpand,
  onNavigate,
  onHandBack,
}: {
  host: string;
  path?: string;
  /** The page's picture. */
  src: string;
  tabs?: number;
  muted?: boolean;
  onToggleSound?: () => void;
  expanded: boolean;
  onExpand?: () => void;
  onNavigate?: BrowserCardProps["onNavigate"];
  onHandBack?: () => void;
}) {
  return (
    <div className={cx(BAR, "gap-2 pr-8 pl-6")}>
      <PictureLight bar="above" pictures={[{ src }]} />
      {onNavigate && (
        <>
          <IconButton variant="ghost" size="sm" icon="chevron-left" aria-label="Back" onClick={() => onNavigate("back")} />
          <IconButton variant="ghost" size="sm" icon="chevron-right" aria-label="Forward" onClick={() => onNavigate("forward")} />
          <IconButton variant="ghost" size="sm" icon="refresh" aria-label="Reload" onClick={() => onNavigate("reload")} />
        </>
      )}
      <Address host={host} path={path} className="ml-6" />
      <TabCount tabs={tabs} />
      <SoundButton muted={muted} onToggle={onToggleSound} />
      {onExpand && (
        <IconButton
          variant="ghost"
          size="sm"
          icon={expanded ? "minimize" : "maximize"}
          aria-label={expanded ? "Back to the chat" : "Larger view"}
          onClick={onExpand}
        />
      )}
      {onHandBack && (
        <Button variant="primary" size="sm" icon="undo" onClick={onHandBack} className="ml-4">
          Hand back
        </Button>
      )}
    </div>
  );
}

/**
 * The agent's browser, live under the activity trail (D70): the page as it changes, where the
 * agent acted, and the moments the person has a say in: it needs them, or they are driving.
 */
export function BrowserCard({
  state,
  host,
  path,
  tabs,
  muted,
  onToggleSound,
  frame,
  target,
  caption,
  ask,
  elsewhere,
  onTakeOver,
  onDecline,
  onHandBack,
  onClose,
  onPageInput,
  onNavigate,
  defaultExpanded = false,
  onViewSize,
  className,
  ...rest
}: BrowserCardProps) {
  const mark = STATES[state];
  const waiting = state === "waiting";
  const driving = state === "driving" && !!frame && !!onPageInput;
  const [expanded, setExpanded] = useState(defaultExpanded);
  useEffect(() => {
    if (state !== "driving") setExpanded(false);
  }, [state]);
  const inline = useRef<HTMLDivElement>(null);
  const larger = useRef<HTMLDivElement>(null);
  const inlineBox = useBox(inline, !!onViewSize);
  const largerBox = useBox(larger, !!onViewSize && driving && expanded);
  const reported = useRef("");
  useEffect(() => {
    const size = onViewSize && viewSize([inlineBox, largerBox], typeof window === "undefined" ? 1 : window.devicePixelRatio);
    const key = size ? `${size.width}x${size.height}` : "";
    if (!size || key === reported.current) return;
    reported.current = key;
    onViewSize!(size);
  }, [inlineBox, largerBox, onViewSize]);
  return (
    <div
      role="group"
      aria-label={`The agent's browser on ${host}`}
      className={cx("relative isolate overflow-hidden rounded-xl surface-glass", className)}
      {...rest}
    >
      {!driving && !elsewhere && (
        <span className="absolute inset-x-0 top-0 -z-10 h-76">
          <PictureLight bar="above" pictures={frame && [{ src: frame.src }]} />
        </span>
      )}
      {driving ? (
        <DriveBar
          host={host}
          path={path}
          src={frame!.src}
          tabs={tabs}
          muted={muted}
          onToggleSound={onToggleSound}
          expanded={false}
          onExpand={() => setExpanded(true)}
          onNavigate={onNavigate}
          onHandBack={onHandBack}
        />
      ) : (
        <div className={cx(BAR, "gap-8 pr-8 pl-14")}>
          <Icon name="globe" size={14} />
          <Address host={host} path={path} />
          <TabCount tabs={tabs} />
          <span className={cx("inline-flex shrink-0 items-center gap-6 type-mono-xs", mark.text)}>
            <span aria-hidden className={cx("size-6 rounded-pill", mark.dot)} />
            {mark.word}
          </span>
          <SoundButton muted={muted} onToggle={onToggleSound} />
          {onTakeOver && !waiting && state !== "driving" && (
            <IconButton variant="ghost" size="sm" icon="hand" aria-label="Take over the browser" onClick={onTakeOver} />
          )}
          {onClose && state !== "driving" && (
            <IconButton variant="ghost" size="sm" icon="close" aria-label="Close the browser" onClick={onClose} />
          )}
        </div>
      )}
      {elsewhere ? (
        <div className="flex flex-col items-start gap-10 border-t border-border px-12 py-12">
          <div className="flex flex-col gap-2">
            <span className="type-ui-strong text-fg">{ask?.title ?? "The agent needs you"}</span>
            <span className="type-small-para text-muted">You can only do this on {elsewhere}.</span>
          </div>
          {onDecline && <Button onClick={onDecline}>Skip this step</Button>}
        </div>
      ) : (
      <div
        ref={inline}
        className="relative overflow-hidden"
        style={{ aspectRatio: frame ? `${frame.width} / ${frame.height}` : "16 / 10" }}
      >
        {driving && !expanded ? (
          <DrivenPage frame={frame!} host={host} onPageInput={onPageInput!} autoFocus />
        ) : frame ? (
          <img src={frame.src} alt={`The page at ${host}`} className="size-full object-contain object-top picture-melt-top" />
        ) : (
          <DotField label="Loading the page" />
        )}
        {state === "working" && frame && target && <Marker frame={frame} target={target} />}
        {state === "working" && caption && (
          <span className="absolute bottom-10 left-10 flex max-w-[calc(100%-20px)] items-center gap-6 rounded-pill border border-border-strong surface-veil py-4 pr-10 pl-8 type-small text-fg shadow-chip">
            <span aria-hidden className="size-6 shrink-0 rounded-pill bg-live" />
            <span className="truncate">{caption}</span>
          </span>
        )}
        {onTakeOver && (state === "working" || state === "idle") && (
          // The picture looks clickable, so it answers a click. A mouse shortcut only: the
          // keyboard has the button in the header.
          <button
            type="button"
            tabIndex={-1}
            aria-hidden
            onClick={onTakeOver}
            className="absolute inset-0 flex cursor-pointer items-center justify-center bg-panel/30 opacity-0 backdrop-blur-[6px] backdrop-saturate-150 transition-opacity hover:opacity-100 motion-reduce:transition-none"
          >
            <span className="inline-flex h-28 items-center gap-6 rounded-sm bg-ink pr-10 pl-8 type-small-strong text-ground shadow-dialog">
              <Icon name="hand" size={13} />
              {state === "working" ? "Take over (stops the agent)" : "Take over"}
            </span>
          </button>
        )}
        {waiting && (
          <div className="absolute inset-0 flex items-center justify-center overflow-y-auto surface-veil p-16">
            <span aria-hidden className="pointer-events-none absolute inset-0 veil-dots" />
            <div className="relative m-auto flex max-w-340 flex-col items-center gap-10 text-center">
              <span className="type-ui-strong text-fg">{ask?.title ?? "The agent needs you"}</span>
              {ask?.detail && <span className="type-small-para text-soft">{ask.detail}</span>}
              <span className="flex flex-wrap justify-center gap-8">
                {onTakeOver && (
                  <Button variant="primary" size="sm" icon="hand" onClick={onTakeOver}>
                    Take over
                  </Button>
                )}
                {onDecline && (
                  <Button size="sm" onClick={onDecline}>
                    Skip this
                  </Button>
                )}
              </span>
            </div>
          </div>
        )}
        {driving && expanded && (
          <button
            type="button"
            onClick={() => setExpanded(false)}
            className="absolute inset-0 flex items-center justify-center bg-panel/70 backdrop-blur-[2px]"
          >
            <span className="inline-flex h-28 items-center gap-6 rounded-sm border border-border-strong surface-float px-10 type-small text-fg shadow-dialog">
              <Icon name="minimize" size={13} />
              In the larger view · bring it back here
            </span>
          </button>
        )}
        {state === "driving" && !driving && (
          <div className="absolute bottom-10 left-10 flex max-w-[calc(100%-20px)] items-center gap-8 rounded-lg border border-border-strong surface-float py-6 pr-6 pl-12 shadow-dialog">
            <span className="truncate type-small text-soft">You have the browser</span>
            {onHandBack && (
              <Button variant="primary" size="sm" icon="undo" onClick={onHandBack}>
                Hand back
              </Button>
            )}
          </div>
        )}
      </div>
      )}
      <GlassEdge className="rounded-xl" />
      {driving && (
        // Escape closes the larger view and the person keeps driving here.
        <Modal open={expanded} onClose={() => setExpanded(false)} label={`The agent's browser on ${host}`}>
          <div
            className="flex flex-col overflow-hidden rounded-xl border border-border-strong surface-lifted shadow-dialog"
            style={{ width: `min(94vw, ${frame!.width}px, calc((92vh - 45px) * ${frame!.width / frame!.height}))` }}
          >
            <DriveBar
              host={host}
              path={path}
              src={frame!.src}
              muted={muted}
              onToggleSound={onToggleSound}
              expanded
              onExpand={() => setExpanded(false)}
              onNavigate={onNavigate}
              onHandBack={onHandBack}
            />
            <div ref={larger} className="border-t border-border bg-panel">
              <DrivenPage frame={frame!} host={host} onPageInput={onPageInput!} escape autoFocus={expanded} />
            </div>
          </div>
        </Modal>
      )}
    </div>
  );
}
