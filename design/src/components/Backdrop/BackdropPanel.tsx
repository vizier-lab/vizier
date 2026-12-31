import { useMemo, useRef, type CSSProperties, type HTMLAttributes } from "react";
import { cx } from "../../lib/cx";
import { BackdropLayer, type BackdropSpec } from "./BackdropLayer";
import { cssOf } from "./color";
import { wordsOn } from "./palette";
import { shadeOf, type BackdropPage } from "./shade";
import { useBackdropColors } from "./useBackdropColors";

export type BackdropPanelProps = {
  /** Without one this is a plain box, so turning a background on or off keeps what is inside. */
  backdrop?: BackdropSpec | null;
  /** What the page is: Home has nothing laid over the background, a conversation the most. */
  page: BackdropPage;
  /** A phone, or a chat no wider than one. */
  narrow?: boolean;
} & HTMLAttributes<HTMLDivElement>;

const SMALL_WORDS = ["--vz-text-soft", "--vz-text-muted", "--vz-text-faint", "--color-soft", "--color-muted", "--color-faint"];

/**
 * A page with a background behind it. The background keeps to the brightness the theme's words read
 * on, small grey words go up a step, and the page's own color is laid where there is most to read.
 * No boxes behind text.
 */
export function BackdropPanel({ backdrop, page, narrow = false, className, style, children, ...rest }: BackdropPanelProps) {
  const ref = useRef<HTMLDivElement>(null);
  const colors = useBackdropColors(ref, !!backdrop);
  const shown = !!backdrop && !!colors;
  const words = useMemo(() => {
    if (!shown) return undefined;
    const color = cssOf(wordsOn(colors));
    return Object.fromEntries(SMALL_WORDS.map((name) => [name, color])) as CSSProperties;
  }, [shown, colors]);
  return (
    <div
      ref={ref}
      data-backdrop={shown ? page : undefined}
      className={cx("relative isolate flex min-h-0 min-w-0 flex-1 flex-col", className)}
      style={{ ...words, ...style }}
      {...rest}
    >
      {shown && (
        <div aria-hidden className="absolute inset-0 -z-10">
          <BackdropLayer spec={backdrop} colors={colors} scale={narrow ? 0.8 : 1} hush={page !== "chat"} reading={page === "chat"} />
          {(["new", "chat"] as const).map((kind) => (
            <div
              key={kind}
              className={cx("pointer-events-none absolute inset-0 transition-opacity duration-[var(--vz-duration-slow)] motion-reduce:transition-none", page !== kind && "opacity-0")}
              style={{ background: shadeOf(kind, narrow)! }}
            />
          ))}
        </div>
      )}
      {children}
    </div>
  );
}
