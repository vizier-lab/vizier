import type { HTMLAttributes, Ref } from "react";
import { cx } from "../../lib/cx";
import { Button } from "../Button/Button";
import { DotLoader } from "../DotLoader/DotLoader";
import { IconButton } from "../IconButton/IconButton";

export type BrowserPanelProps = {
  /** "fares.example". */
  host: string;
  /** "/login", drawn quieter than the host. */
  path?: string;
  /** Where the page goes: the app lays the live browser over this box, edge to edge, and clips it
   *  to the box's bottom corners. */
  viewportRef?: Ref<HTMLDivElement>;
  onHandBack: () => void;
  /** Close the panel and keep control. */
  onHide: () => void;
} & Omit<HTMLAttributes<HTMLDivElement>, "title">;

/**
 * The agent's browser while the person drives it (D72): the real page inside the app, under who
 * has it and where it is. The page is a system window, so nothing can be drawn over it.
 */
export function BrowserPanel({ host, path, viewportRef, onHandBack, onHide, className, ...rest }: BrowserPanelProps) {
  return (
    <div
      className={cx(
        "flex h-[min(760px,86vh)] w-[min(1100px,92vw)] flex-col overflow-hidden rounded-xl border border-border-strong surface-float shadow-dialog",
        className,
      )}
      {...rest}
    >
      <div className="flex h-44 shrink-0 items-center gap-10 border-b border-border pr-8 pl-14">
        <span className="inline-flex shrink-0 items-center gap-6 type-small-strong text-fg">
          <span aria-hidden className="size-6 rounded-pill bg-ink" />
          You’re driving
        </span>
        <span className="min-w-0 flex-1 truncate type-mono-sm" title={`${host}${path ?? ""}`}>
          <span className="text-muted">{host}</span>
          {path && <span className="text-faint">{path}</span>}
        </span>
        <Button variant="primary" size="sm" icon="hand" onClick={onHandBack}>
          Hand back
        </Button>
        <IconButton variant="ghost" size="sm" icon="close" aria-label="Hide the browser" onClick={onHide} />
      </div>
      <div ref={viewportRef} className="flex min-h-0 flex-1 items-center justify-center rounded-b-xl bg-panel">
        <DotLoader tone="muted" label="Showing the browser" />
      </div>
    </div>
  );
}
