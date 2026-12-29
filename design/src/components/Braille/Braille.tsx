import { useEffect, useState, type HTMLAttributes } from "react";
import { cx } from "../../lib/cx";

const FRAMES = "⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏";

export type BrailleProps = Omit<HTMLAttributes<HTMLSpanElement>, "children">;

/**
 * The braille spinner, in the color and size of the text it is in: one frame every 80ms, still under
 * reduced motion. It is decorative, so the words beside it say what is happening.
 */
export function Braille({ className, ...rest }: BrailleProps) {
  const [frame, setFrame] = useState(0);
  useEffect(() => {
    if (window.matchMedia?.("(prefers-reduced-motion: reduce)").matches) return;
    const id = window.setInterval(() => setFrame((f) => (f + 1) % FRAMES.length), 80);
    return () => window.clearInterval(id);
  }, []);
  return (
    <span aria-hidden className={cx("shrink-0 text-center font-mono leading-none", className)} {...rest}>
      {FRAMES[frame]}
    </span>
  );
}
