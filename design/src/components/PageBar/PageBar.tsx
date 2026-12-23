import type { ReactNode } from "react";
import { cx } from "../../lib/cx";

export type PageBarProps = {
  /** The title, or what stands in for it: plain, straight on the page. */
  children: ReactNode;
  /** The page's buttons, in a small box that floats over the page like the message box. One alone has no box.
   * A button with words has a fill or an outline: a ghost one reads as a label there. */
  actions?: ReactNode;
  /** On a phone, buttons that don't fit beside the title go under it. */
  wrap?: boolean;
  className?: string;
};

/**
 * The top of a page: its title in the corner, and its buttons in a floating box in the other.
 * Inside something marked `data-scrolled`, which draws `surface-under-bar` behind it, the box gives
 * way to that solid header. It takes 56px; a page that scrolls under it starts its content that far down. On a phone the top
 * bar is the header, so this is a plain row under it.
 */
export function PageBar({ children, actions, wrap, className }: PageBarProps) {
  return (
    <div
      className={cx(
        "relative z-20 flex min-h-56 min-w-0 shrink-0 items-center gap-x-12 gap-y-12 px-16 sm:px-24 lg:flex-nowrap lg:pr-12",
        wrap && "flex-wrap py-12 lg:py-0",
        className,
      )}
    >
      <div className={cx("flex min-w-0 items-center gap-12 lg:flex-1", wrap ? "max-w-full grow" : "flex-1")}>
        {children}
      </div>
      {actions && (
        <div
          className={cx(
            "flex min-w-0 items-center gap-8",
            wrap ? "max-w-full flex-wrap" : "shrink-0",
            "lg:shrink-0 lg:flex-nowrap lg:rounded-xl lg:border lg:border-transparent lg:p-4",
            "transition-[background-color,box-shadow] duration-150 motion-reduce:transition-none",
            // One button alone, such as the bell, needs no box around it.
            "lg:has-[>:nth-child(2)]:surface-lifted lg:has-[>:nth-child(2)]:shadow-lift",
            "lg:in-data-scrolled:has-[>:nth-child(2)]:bg-transparent lg:in-data-scrolled:has-[>:nth-child(2)]:shadow-none",
          )}
        >
          {actions}
        </div>
      )}
    </div>
  );
}
