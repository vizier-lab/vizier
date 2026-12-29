import type { HTMLAttributes, ReactNode } from "react";
import { cx } from "../../lib/cx";
import { IconButton } from "../IconButton/IconButton";
import { GlassEdge, PictureLight } from "../PictureLight/PictureLight";

export type InteractivePageProps = {
  title: ReactNode;
  /** Opens the page full screen. */
  onFullscreen?: () => void;
  /** Beside the title: "sandboxed page" for agent HTML (the default), "interface" for a generated one. `null` hides it. */
  label?: ReactNode;
  /** More header actions beside full screen: Download, Save as PDF. */
  actions?: ReactNode;
  /** Open full screen: the frame takes its container's whole height and the body fills what the header leaves. */
  fill?: boolean;
  /** The sandboxed iframe (or, in the catalogue, a stand-in). */
  children: ReactNode;
} & Omit<HTMLAttributes<HTMLElement>, "title">;

/**
 * The frame around agent-made HTML in a reply (X47): title, "sandboxed page", full screen. The page
 * can't be read from out here, so unlike a picture's its bar takes no color from it.
 */
export function InteractivePage({ title, label = "sandboxed page", onFullscreen, actions, fill = false, children, className, ...rest }: InteractivePageProps) {
  return (
    <section className={cx("relative isolate overflow-hidden rounded-xl surface-glass", fill && "flex h-full flex-col", className)} {...rest}>
      <header className="relative isolate flex h-44 shrink-0 items-center gap-8 overflow-hidden pr-8 pl-14">
        <PictureLight bar="above" />
        <h3 className="min-w-0 flex-1 truncate type-ui-medium text-fg">{title}</h3>
        {label !== null && <span className="type-mono-xs text-soft">{label}</span>}
        {actions}
        {onFullscreen && (
          <IconButton variant="ghost" size="sm" icon="maximize" aria-label={fill ? "Exit full screen" : "Open full screen"} onClick={onFullscreen} />
        )}
      </header>
      <div className={cx("bg-ground", fill && "flex min-h-0 flex-1 flex-col")}>{children}</div>
      <GlassEdge className="rounded-xl" />
    </section>
  );
}
