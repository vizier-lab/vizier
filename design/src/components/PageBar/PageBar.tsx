import type { ReactNode } from "react";
import { cx } from "../../lib/cx";

export type PageBarProps = {
  /** The title, or what stands in for it: plain, straight on the page. */
  children: ReactNode;
  /** The page's buttons, in a small box that floats over the page like the message box. One alone has no box.
   * A button with words has a fill or an outline: a ghost one reads as a label there. */
  actions?: ReactNode;
  /** On a phone, buttons that don't fit beside the title go under it. So they do wherever the bar has little
   * room, when it is in a `@container`. */
  wrap?: boolean;
  className?: string;
};

/**
 * The top of a page: its title in the corner, and its buttons in a floating box in the other.
 * It takes 56px, and nothing is drawn behind it: a page that scrolls under it starts its content that
 * far down and goes out below the title (`melt-under`). On a phone the top bar is the header, so this is
 * a plain row under it.
 */
export function PageBar({ children, actions, wrap, className }: PageBarProps) {
  return (
    <div
      className={cx(
        "relative z-20 flex min-h-56 min-w-0 shrink-0 items-center gap-x-12 gap-y-12 px-16 sm:px-24 lg:flex-nowrap lg:pr-12",
        wrap && "flex-wrap py-12 lg:py-0 lg:@max-[640px]:flex-wrap lg:@max-[640px]:gap-y-4 lg:@max-[640px]:pt-12 lg:@max-[640px]:pb-8",
        className,
      )}
    >
      <div className={cx("flex min-w-0 items-center gap-12 lg:flex-1", wrap ? "max-w-full grow lg:@max-[640px]:basis-full" : "flex-1")}>
        {children}
      </div>
      {actions && (
        <div
          className={cx(
            "flex min-w-0 items-center gap-8",
            wrap ? "max-w-full flex-wrap lg:@max-[640px]:ml-auto" : "shrink-0",
            "lg:shrink-0 lg:flex-nowrap lg:rounded-xl lg:border lg:border-transparent lg:p-4",
            // One button alone, such as the bell, needs no box around it.
            "lg:has-[>:nth-child(2)]:surface-lifted lg:has-[>:nth-child(2)]:shadow-lift",
          )}
        >
          {actions}
        </div>
      )}
    </div>
  );
}
