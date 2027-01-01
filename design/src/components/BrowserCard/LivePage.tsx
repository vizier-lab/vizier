import { useEffect, useRef, useState, type RefObject } from "react";
import { cx } from "../../lib/cx";
import { keyInput, modifiers, mouseButton, pagePoint, type PageInput } from "./pageInput";

/** The latest picture of a page, and how large the page is in its own pixels. */
export type PageFrame = { src: string; width: number; height: number };
/** Where the agent last acted, in the page's own pixels. */
export type PageTarget = { x: number; y: number; w: number; h: number };

/** The size `ref` is drawn at, while it is on the page. */
export function useBox(ref: RefObject<HTMLElement | null>, on: boolean): { width: number; height: number } | undefined {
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
export function Marker({ frame, target }: { frame: PageFrame; target: PageTarget }) {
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
export function DrivenPage({
  frame,
  host,
  onPageInput,
  escape,
  autoFocus,
  fill,
}: {
  frame: PageFrame;
  host: string;
  onPageInput: (input: PageInput) => void;
  escape?: boolean;
  autoFocus?: boolean;
  /** The page is laid out for this space: its picture covers it while the two catch up. */
  fill?: boolean;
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
      <img src={frame.src} alt="" draggable={false} className={cx("pointer-events-none size-full select-none", fill ? "object-fill" : "object-contain object-top")} />
    </div>
  );
}
